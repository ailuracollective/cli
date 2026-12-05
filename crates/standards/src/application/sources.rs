use serde::Serialize;

use crate::Error;
use crate::version::provision::{self, Provisioned, Transport};
use crate::version::store::{RepositoryStore, Store};

/// Port for version listing/download operations.
pub trait VersionSources {
    fn list_local(&self, repo: &str) -> Result<LocalVersionsOutput, Error>;
    fn list_remote(&self, repo: &str) -> Result<RemoteVersionsOutput, Error>;
    fn download(&self, repo: &str, requested: &str, refresh: bool)
    -> Result<DownloadOutput, Error>;
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalVersionsOutput {
    pub repository: String,
    pub root: String,
    pub versions: Vec<LocalVersion>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalVersion {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RemoteVersionsOutput {
    pub repository: String,
    pub versions: Vec<RemoteVersion>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RemoteVersion {
    pub number: usize,
    pub version: String,
    pub downloaded: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DownloadOutput {
    pub version: String,
    pub path: String,
    pub commit: String,
    pub downloaded: bool,
}

/// Lists locally stored versions. Works without network access.
pub(crate) fn list_local(store: &Store, repo: &str) -> Result<LocalVersionsOutput, Error> {
    let repo_store = store.for_repository(repo)?;
    let versions = repo_store.installed()?;

    let mut items = Vec::new();
    for version in &versions {
        let commit = repo_store
            .cached_with_commit(version)?
            .map(|(_, c)| c)
            .filter(|c| !c.is_empty());
        items.push(LocalVersion {
            version: version.clone(),
            commit,
        });
    }
    Ok(LocalVersionsOutput {
        repository: repo.to_string(),
        root: store.root().display().to_string(),
        versions: items,
    })
}

/// Lists remote versions, numbered for download selection.
pub(crate) fn list_remote(
    transport: &dyn Transport,
    repo: &str,
    store: &Store,
) -> Result<RemoteVersionsOutput, Error> {
    let repo_store = store.for_repository(repo)?;
    let versions = transport.versions()?;

    let mut items = Vec::new();
    for (index, version) in versions.iter().enumerate() {
        let downloaded = repo_store.cached(version)?.is_some();
        items.push(RemoteVersion {
            number: index + 1,
            version: version.clone(),
            downloaded,
        });
    }
    Ok(RemoteVersionsOutput {
        repository: repo.to_string(),
        versions: items,
    })
}

/// Downloads a version selected by number or tag.
pub(crate) fn download(
    transport: &dyn Transport,
    store: &RepositoryStore,
    requested: &str,
    refresh: bool,
) -> Result<DownloadOutput, Error> {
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

    let (path, commit, downloaded) = match provision::ensure(transport, store, &reference, refresh)?
    {
        Provisioned::Reused {
            path: directory,
            commit,
        } => (directory, commit, false),
        Provisioned::Downloaded {
            path: directory,
            commit,
        } => (directory, commit, true),
    };
    Ok(DownloadOutput {
        version: reference,
        path: path.display().to_string(),
        commit,
        downloaded,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::{download, list_local, list_remote};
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
        let out = list_local(&store, REPO).expect("list");
        assert!(out.versions.is_empty());
        assert_eq!(out.repository, REPO);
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

        let out = list_local(&store, "ACME/Std").expect("list");
        let versions: Vec<_> = out.versions.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(versions, vec!["release/1.0", "v0.5.0"]);
        assert!(
            out.versions
                .iter()
                .all(|v| v.commit.as_deref() == Some(COMMIT))
        );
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

        let out = list_remote(&transport, "acme/std", &store).expect("list");
        assert_eq!(out.versions.len(), 2);
        assert_eq!(out.versions[0].number, 1);
        assert_eq!(out.versions[0].version, "v1.0.0");
        assert!(!out.versions[0].downloaded);
        assert_eq!(out.versions[1].number, 2);
        assert!(out.versions[1].downloaded);
    }

    #[test]
    fn download_uses_cache_and_refresh_fetches_again() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository(REPO)
            .unwrap();
        let transport = MovingTransport {
            resolved: RefCell::new(0),
            fetched: RefCell::new(Vec::new()),
        };

        download(&transport, &store, "v1.0.0", false).expect("download");
        download(&transport, &store, "v1.0.0", false).expect("reuse");
        assert_eq!(transport.fetched.borrow().len(), 1);

        download(&transport, &store, "v1.0.0", true).expect("refresh");
        assert_eq!(transport.fetched.borrow().len(), 2);
    }
}
