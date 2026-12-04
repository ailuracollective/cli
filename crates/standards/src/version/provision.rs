use std::path::PathBuf;

use crate::Error;
use crate::version::store::{RepositoryStore, is_commit};

/// The versions a remote repository publishes.
pub trait Transport {
    /// Tag of the latest published release.
    fn latest_release(&self) -> Result<String, Error>;

    fn versions(&self) -> Result<Vec<String>, Error>;

    /// Resolves a selector to the full commit ID before fetching its archive.
    fn resolve_commit(&self, _reference: &str) -> Result<String, Error> {
        Err(Error::Remote("transport cannot resolve commits".into()))
    }

    /// Fetches the `.tar.gz` snapshot of one reference.
    fn fetch(&self, reference: &str) -> Result<Vec<u8>, Error>;
}

/// How a reference ended up available locally.
#[derive(Debug, PartialEq, Eq)]
pub enum Provisioned {
    Downloaded { path: PathBuf, commit: String },
    Reused { path: PathBuf, commit: String },
}

impl Provisioned {
    pub fn into_path(self) -> PathBuf {
        match self {
            Self::Downloaded { path, .. } | Self::Reused { path, .. } => path,
        }
    }

    pub fn commit(&self) -> &str {
        match self {
            Self::Downloaded { commit, .. } | Self::Reused { commit, .. } => commit,
        }
    }
}

/// Makes one reference available in the store.
///
/// This is the single place that decides whether a version must be fetched:
/// cached aliases work offline, while branch refreshes resolve the current
/// commit again. Only immutable commit objects are published.
pub fn ensure(
    transport: &dyn Transport,
    store: &RepositoryStore,
    reference: &str,
    refresh: bool,
) -> Result<Provisioned, Error> {
    if !refresh {
        if let Some((path, commit)) = store.cached_with_commit(reference)? {
            return Ok(Provisioned::Reused { path, commit });
        }
    }

    let commit = transport.resolve_commit(reference)?.to_ascii_lowercase();
    if !is_commit(&commit) {
        return Err(Error::Remote("remote returned an invalid commit ID".into()));
    }

    let provisioned = match store.object(&commit) {
        Some(path) => Provisioned::Reused {
            path,
            commit: commit.clone(),
        },
        None => {
            let tarball = transport.fetch(&commit)?;
            Provisioned::Downloaded {
                path: store.publish(&commit, &tarball)?,
                commit: commit.clone(),
            }
        }
    };
    store.remember(reference, &commit)?;
    Ok(provisioned)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{Provisioned, Transport, ensure};
    use crate::Error;
    use crate::Store;
    use crate::test_support::{TempDir, tarball};

    struct FakeTransport {
        fetches: Cell<u32>,
        contents: &'static str,
    }

    impl FakeTransport {
        fn new(contents: &'static str) -> Self {
            Self {
                fetches: Cell::new(0),
                contents,
            }
        }
    }

    impl Transport for FakeTransport {
        fn latest_release(&self) -> Result<String, Error> {
            Ok("v1.0.0".to_string())
        }

        fn versions(&self) -> Result<Vec<String>, Error> {
            Ok(vec!["v1.0.0".to_string()])
        }

        fn resolve_commit(&self, _reference: &str) -> Result<String, Error> {
            Ok(if self.contents == "new\n" { "b" } else { "a" }.repeat(40))
        }

        fn fetch(&self, _reference: &str) -> Result<Vec<u8>, Error> {
            self.fetches.set(self.fetches.get() + 1);
            Ok(tarball(&[("root/.github/labels.yml", self.contents)]))
        }
    }

    #[test]
    fn an_immutable_reference_is_fetched_once() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository("acme/std")
            .unwrap();
        let transport: FakeTransport = FakeTransport::new("one\n");

        let first = ensure(&transport, &store, "v1.0.0", false).expect("first");
        assert!(matches!(first, Provisioned::Downloaded { .. }));
        assert_eq!(transport.fetches.get(), 1);

        let second = ensure(&transport, &store, "v1.0.0", false).expect("second");
        assert!(matches!(&second, Provisioned::Reused { .. }));
        assert_eq!(
            transport.fetches.get(),
            1,
            "a stored version must be reused"
        );

        let content =
            std::fs::read_to_string(second.into_path().join(".github/labels.yml")).unwrap();
        assert_eq!(content, "one\n");
    }

    #[test]
    fn refreshing_a_mutable_reference_fetches_again() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository("acme/std")
            .unwrap();

        let original = ensure(&FakeTransport::new("old\n"), &store, "HEAD", true).expect("first");
        let refreshed =
            ensure(&FakeTransport::new("new\n"), &store, "HEAD", true).expect("refresh");

        assert!(matches!(&refreshed, Provisioned::Downloaded { .. }));
        let content =
            std::fs::read_to_string(refreshed.into_path().join(".github/labels.yml")).unwrap();
        assert_eq!(content, "new\n");
        assert_eq!(
            std::fs::read_to_string(original.into_path().join(".github/labels.yml")).unwrap(),
            "old\n"
        );
    }

    #[test]
    fn a_failed_download_does_not_publish_a_version() {
        struct Broken;

        impl Transport for Broken {
            fn latest_release(&self) -> Result<String, Error> {
                Err(Error::Remote("network down".to_string()))
            }

            fn versions(&self) -> Result<Vec<String>, Error> {
                Ok(vec![])
            }

            fn resolve_commit(&self, _reference: &str) -> Result<String, Error> {
                Ok("a".repeat(40))
            }

            fn fetch(&self, _reference: &str) -> Result<Vec<u8>, Error> {
                Err(Error::Remote("network down".to_string()))
            }
        }

        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository("acme/std")
            .unwrap();

        assert!(ensure(&Broken, &store, "v1.0.0", false).is_err());
        assert!(store.cached("v1.0.0").unwrap().is_none());
    }
}
