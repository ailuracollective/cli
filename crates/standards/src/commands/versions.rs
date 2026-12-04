use std::io::Write;

use crate::Error;
use crate::cli::{Standards, VersionsIntent, VersionsRequest};
use crate::version::provision::{Provisioned, Transport, ensure};
use crate::version::store::{RepositoryStore, Store};

/// `standards versions`: local, remote, or download, decided by one enum.
pub fn run(
    group: &Standards,
    request: &VersionsRequest,
    stdout: &mut impl Write,
) -> Result<(), Error> {
    match request.intent() {
        // Local listing must keep working without network access.
        VersionsIntent::Local => local(&Store::open()?, group.repo(), stdout),
        VersionsIntent::Remote => {
            let (transport, store) = super::compose(group.repo())?;
            remote(&transport, group.repo(), &store, stdout)
        }
        VersionsIntent::Download(selector) => {
            let (transport, store) = super::compose(group.repo())?;
            download(
                &transport,
                &store.for_repository(group.repo())?,
                &selector,
                request.refresh,
                stdout,
            )
        }
    }
}

/// `standards versions`: what is stored locally. Works without network access.
pub fn local(store: &Store, repo: &str, stdout: &mut impl Write) -> Result<(), Error> {
    let repo_store = store.for_repository(repo)?;
    let versions = repo_store.installed()?;

    if versions.is_empty() {
        writeln!(
            stdout,
            "no versions stored yet; run 'standards versions --remote' to see what is available"
        )?;
        return Ok(());
    }

    writeln!(stdout, "local versions in {}", store.root().display())?;
    for version in versions {
        let commit = repo_store
            .cached_with_commit(&version)?
            .map(|(_, c)| c)
            .unwrap_or_default();
        if commit.is_empty() {
            writeln!(stdout, "  {version}")?;
        } else {
            writeln!(stdout, "  {version} ({commit})")?;
        }
    }
    Ok(())
}

/// `standards versions --remote`: what the remote publishes, numbered for
/// `--download`.
pub fn remote(
    transport: &dyn Transport,
    repo: &str,
    store: &Store,
    stdout: &mut impl Write,
) -> Result<(), Error> {
    let store = store.for_repository(repo)?;
    let versions = transport.versions()?;

    if versions.is_empty() {
        writeln!(stdout, "{repo} publishes no versions")?;
        return Ok(());
    }

    writeln!(stdout, "available versions for {repo}")?;
    for (index, version) in versions.iter().enumerate() {
        let stored = if store.cached(version)?.is_some() {
            " (downloaded)"
        } else {
            ""
        };
        writeln!(stdout, "  {}. {version}{stored}", index + 1)?;
    }
    Ok(())
}

/// `standards versions --download=<number|tag>`.
pub fn download(
    transport: &dyn Transport,
    store: &RepositoryStore,
    requested: &str,
    refresh: bool,
    stdout: &mut impl Write,
) -> Result<(), Error> {
    // A tag needs no listing, so an already stored tag works without network.
    let reference = match requested.parse::<usize>() {
        Ok(number) => {
            let versions = transport.versions()?;
            if number == 0 || number > versions.len() {
                return Err(Error::NoVersionNumber {
                    requested: number,
                    available: versions.len(),
                });
            }
            versions[number - 1].clone()
        }
        Err(_) => requested.to_string(),
    };

    match ensure(transport, store, &reference, refresh)? {
        Provisioned::Reused {
            path: directory,
            commit,
        } => writeln!(
            stdout,
            "{reference} is already stored in {} (commit: {commit})",
            directory.display()
        )?,
        Provisioned::Downloaded {
            path: directory,
            commit,
        } => writeln!(
            stdout,
            "downloaded {reference} into {} (commit: {commit})",
            directory.display()
        )?,
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::{download, local, remote};
    use crate::Error;
    use crate::Store;
    use crate::test_support::{TempDir, tarball};
    use crate::version::provision::Transport;

    const REPO: &str = "acme/std";
    const COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    struct FakeTransport {
        versions: Vec<String>,
        fetches: RefCell<Vec<String>>,
    }

    /// Resolves a different commit each time, standing in for a re-cut tag.
    struct MovingTransport {
        resolved: RefCell<usize>,
        fetched: RefCell<Vec<String>>,
    }

    impl Transport for MovingTransport {
        fn latest_release(&self) -> Result<String, Error> {
            Ok("v1.0.0".into())
        }

        fn versions(&self) -> Result<Vec<String>, Error> {
            Ok(vec!["v1.0.0".into()])
        }

        fn resolve_commit(&self, _reference: &str) -> Result<String, Error> {
            let mut calls = self.resolved.borrow_mut();
            *calls += 1;
            Ok(if *calls == 1 {
                "a".repeat(40)
            } else {
                "b".repeat(40)
            })
        }

        fn fetch(&self, reference: &str) -> Result<Vec<u8>, Error> {
            self.fetched.borrow_mut().push(reference.to_string());
            Ok(tarball(&[("root/.github/labels.yml", "x\n")]))
        }
    }

    impl FakeTransport {
        fn new(versions: &[&str]) -> Self {
            Self {
                versions: versions.iter().map(|v| v.to_string()).collect(),
                fetches: RefCell::new(Vec::new()),
            }
        }
    }

    impl Transport for FakeTransport {
        fn latest_release(&self) -> Result<String, Error> {
            Ok(self.versions.first().cloned().unwrap_or_default())
        }

        fn versions(&self) -> Result<Vec<String>, Error> {
            Ok(self.versions.clone())
        }

        fn resolve_commit(&self, reference: &str) -> Result<String, Error> {
            self.fetches.borrow_mut().push(reference.to_string());
            Ok(COMMIT.into())
        }

        fn fetch(&self, reference: &str) -> Result<Vec<u8>, Error> {
            assert_eq!(reference, COMMIT);
            Ok(tarball(&[("root/.github/labels.yml", "x\n")]))
        }
    }

    #[test]
    fn local_listing_is_empty_and_offline_safe() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let mut stdout = Vec::new();

        local(&store, REPO, &mut stdout).expect("list");

        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains("no versions stored yet"), "{text}");
    }

    #[test]
    fn local_listing_shows_stored_versions_only() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let scoped = store.for_repository(REPO).unwrap();
        scoped.publish(COMMIT, &tarball(&[("r/a", "1")])).unwrap();
        scoped.remember("release/1.0", COMMIT).unwrap();
        scoped.remember("v0.5.0", COMMIT).unwrap();
        let other = store.for_repository("acme/other").unwrap();
        other.publish(COMMIT, &tarball(&[("r/a", "2")])).unwrap();
        other.remember("other", COMMIT).unwrap();

        let mut stdout = Vec::new();
        local(&store, "ACME/Std", &mut stdout).expect("list");

        let text = String::from_utf8(stdout).unwrap();
        assert!(text.ends_with("  release/1.0 (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)\n  v0.5.0 (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)\n"), "{text}");
    }

    #[test]
    fn remote_listing_is_numbered_and_marks_downloaded_versions() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let scoped = store.for_repository(REPO).unwrap();
        scoped.publish(COMMIT, &tarball(&[("r/a", "2")])).unwrap();
        scoped.remember("v0.5.0", COMMIT).unwrap();
        let other = store.for_repository("acme/other").unwrap();
        other.publish(COMMIT, &tarball(&[("r/a", "1")])).unwrap();
        other.remember("v1.0.0", COMMIT).unwrap();
        let transport = FakeTransport::new(&["v1.0.0", "v0.5.0"]);

        let mut stdout = Vec::new();
        remote(&transport, "acme/std", &store, &mut stdout).expect("list");

        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains("  1. v1.0.0\n"), "{text}");
        assert!(text.contains("  2. v0.5.0 (downloaded)\n"), "{text}");
    }

    #[test]
    fn download_by_number_installs_that_version() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository(REPO)
            .unwrap();
        let transport = FakeTransport::new(&["v1.0.0", "v0.5.0"]);

        let mut stdout = Vec::new();
        download(&transport, &store, "2", false, &mut stdout).expect("download");

        assert_eq!(*transport.fetches.borrow(), vec!["v0.5.0".to_string()]);
        assert!(store.cached("v0.5.0").unwrap().is_some());
        assert!(store.cached("v1.0.0").unwrap().is_none());
        assert!(
            String::from_utf8(stdout)
                .unwrap()
                .contains("downloaded v0.5.0")
        );
    }

    #[test]
    fn download_accepts_a_tag_and_skips_an_already_stored_version() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository(REPO)
            .unwrap();
        let transport = FakeTransport::new(&["v1.0.0"]);

        let mut stdout = Vec::new();
        download(&transport, &store, "v9.9.9", false, &mut stdout).expect("download by tag");
        assert_eq!(*transport.fetches.borrow(), vec!["v9.9.9".to_string()]);

        let mut stdout = Vec::new();
        download(&transport, &store, "v9.9.9", false, &mut stdout).expect("cached download");
        assert_eq!(
            transport.fetches.borrow().len(),
            1,
            "a stored version must not be downloaded again"
        );
        assert!(
            String::from_utf8(stdout)
                .unwrap()
                .contains("already stored")
        );
    }

    #[test]
    fn refresh_re_resolves_a_tag_that_was_moved() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository(REPO)
            .unwrap();
        let transport = MovingTransport {
            resolved: RefCell::new(0),
            fetched: RefCell::new(Vec::new()),
        };
        let mut stdout = Vec::new();

        download(&transport, &store, "v1.0.0", false, &mut stdout).expect("first");
        let before = store.cached("v1.0.0").unwrap().expect("cached");

        download(&transport, &store, "v1.0.0", true, &mut stdout).expect("refresh");
        let after = store.cached("v1.0.0").unwrap().expect("cached");

        assert_ne!(before, after, "a moved tag must repoint the alias");
        assert_eq!(
            transport.fetched.borrow().len(),
            2,
            "the new commit must be fetched, not reused"
        );
    }

    #[test]
    fn an_out_of_range_number_is_rejected() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository(REPO)
            .unwrap();
        let transport = FakeTransport::new(&["v1.0.0", "v0.5.0"]);

        let mut stdout = Vec::new();
        let err = match download(&transport, &store, "9", false, &mut stdout) {
            Ok(()) => panic!("must not succeed"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "no version number 9: 2 versions available");
        assert!(transport.fetches.borrow().is_empty());
    }
}
