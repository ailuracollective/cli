use std::path::PathBuf;

use crate::application::ports::{SourceError, SourceProvider, SourceResult};
use crate::infrastructure::cache::{RepositoryStore, Snapshot, Store};

/// The reference a source names.
pub fn reference(provider: &dyn SourceProvider, source: &SourceKind) -> SourceResult<String> {
    match source {
        SourceKind::Branch => Ok("HEAD".to_string()),
        SourceKind::Rev(reference) => resolve_version_selector(provider, reference),
        SourceKind::LatestRelease => provider.latest_release(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceKind {
    LatestRelease,
    Branch,
    Rev(String),
}

impl SourceKind {
    pub fn is_mutable(&self) -> bool {
        matches!(self, Self::Branch)
    }
}

fn resolve_version_selector(provider: &dyn SourceProvider, selector: &str) -> SourceResult<String> {
    let selector = selector.trim();
    if looks_like_constraint(selector) {
        let versions = provider.versions()?;
        if let Some(found) = select_matching_version(selector, &versions) {
            return Ok(found);
        }
        return Err(SourceError::NoSuchVersion {
            repo: "standards".to_string(),
            reference: selector.to_string(),
        });
    }
    Ok(selector.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CachePolicy {
    /// Normal: read cache, write missing objects/aliases.
    ReadWrite,
    /// Dry-run: read existing cache only; never persist writes. Missing objects
    /// are fetched into a temporary disposable store.
    ReadOnly,
}

#[derive(Debug)]
pub struct Resolved {
    pub snapshot: Snapshot,
    pub reference: String,
    pub commit: String,
}

pub fn resolve(
    repo: &str,
    source: &SourceKind,
    provider: &dyn SourceProvider,
    store: &Store,
    cache: CachePolicy,
) -> SourceResult<Resolved> {
    let reference = reference(provider, source)?;
    let store = store.for_repository(repo)?;
    let (path, commit) = ensure(provider, &store, &reference, source.is_mutable(), cache)?;
    Ok(Resolved {
        snapshot: Snapshot::new(format!("{repo}@{reference}"), path),
        reference,
        commit,
    })
}

fn ensure(
    provider: &dyn SourceProvider,
    store: &RepositoryStore,
    reference: &str,
    refresh: bool,
    cache: CachePolicy,
) -> SourceResult<(PathBuf, String)> {
    if !refresh {
        if let Some((path, commit)) = store.cached_with_commit(reference)? {
            return Ok((path, commit));
        }
    }

    let commit = provider.resolve_commit(reference)?.to_ascii_lowercase();
    if !is_commit(&commit) {
        return Err(SourceError::Remote(
            "remote returned an invalid commit ID".into(),
        ));
    }

    if let Some(path) = store.object(&commit)? {
        if cache == CachePolicy::ReadWrite {
            store.remember(reference, &commit)?;
        }
        return Ok((path, commit));
    }

    let tarball = provider.fetch(&commit)?;
    let path = match cache {
        CachePolicy::ReadWrite => {
            let path = store.publish(&commit, &tarball)?;
            store.remember(reference, &commit)?;
            path
        }
        CachePolicy::ReadOnly => {
            // Temporary disposable acquisition: extract to a temp dir, no persistent writes.
            let temp = temp_store_root()?;
            let target = temp.join(&commit);
            std::fs::create_dir_all(&target)?;
            crate::infrastructure::cache::archive::extract_tar_gz(&tarball, &target)
                .map_err(SourceError::Io)?;
            // Path remains valid for process lifetime; temp dir is disposable.
            target
        }
    };
    Ok((path, commit))
}

fn temp_store_root() -> SourceResult<PathBuf> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let base = std::env::temp_dir().join(format!(
        "ailura-dry-run-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&base)?;
    Ok(base)
}

pub fn is_commit(value: &str) -> bool {
    crate::infrastructure::cache::store::is_commit(value)
}

// --- pure selector matching (belongs to domain/#22) ---

pub fn looks_like_constraint(selector: &str) -> bool {
    ailura_standard::domain::version::looks_like_constraint(selector)
}

pub fn select_matching_version(selector: &str, versions: &[String]) -> Option<String> {
    ailura_standard::domain::version::select_matching_version(selector, versions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::SourceResult;
    use std::cell::Cell;
    use std::fs;

    struct FakeProvider {
        fetches: Cell<usize>,
        commit: String,
    }
    impl FakeProvider {
        fn new(commit: &str) -> Self {
            Self {
                fetches: Cell::new(0),
                commit: commit.into(),
            }
        }
    }
    impl SourceProvider for FakeProvider {
        fn latest_release(&self) -> SourceResult<String> {
            Ok("v1.0.0".into())
        }
        fn versions(&self) -> SourceResult<Vec<String>> {
            Ok(vec!["v1.0.0".into()])
        }
        fn resolve_commit(&self, _reference: &str) -> SourceResult<String> {
            Ok(self.commit.clone())
        }
        fn fetch(&self, _reference: &str) -> SourceResult<Vec<u8>> {
            self.fetches.set(self.fetches.get() + 1);
            let mut bytes = Vec::new();
            {
                let enc = flate2::write::GzEncoder::new(&mut bytes, flate2::Compression::none());
                let mut b = tar::Builder::new(enc);
                let mut h = tar::Header::new_gnu();
                let content = b"hi";
                h.set_size(content.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append_data(&mut h, "root/a.txt", &content[..]).unwrap();
                let enc = b.into_inner().unwrap();
                enc.finish().unwrap();
            }
            Ok(bytes)
        }
    }

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ailura-src-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn dry_run_does_not_persist_cache() {
        let dir = tempdir("dry");
        let store = Store::at(dir.clone());
        let provider = FakeProvider::new("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let resolved = resolve(
            "acme/repo",
            &SourceKind::LatestRelease,
            &provider,
            &store,
            CachePolicy::ReadOnly,
        )
        .unwrap();
        assert_eq!(resolved.commit, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let repo_store = store.for_repository("acme/repo").unwrap();
        assert!(repo_store.cached_with_commit("v1.0.0").unwrap().is_none());
        assert!(
            repo_store
                .object("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
                .unwrap()
                .is_none()
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn fetches_once_per_immutable_commit() {
        let dir = tempdir("once");
        let store = Store::at(dir.clone());
        let provider = FakeProvider::new("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let _ = resolve(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        let _ = resolve(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        assert_eq!(provider.fetches.get(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cached_read_works_offline_after_first_fetch() {
        let dir = tempdir("offline");
        let store = Store::at(dir.clone());
        let provider = FakeProvider::new("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let _ = resolve(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        // offline provider fails if called
        struct Offline;
        impl SourceProvider for Offline {
            fn latest_release(&self) -> SourceResult<String> {
                Err(SourceError::Remote("offline".into()))
            }
            fn versions(&self) -> SourceResult<Vec<String>> {
                Err(SourceError::Remote("offline".into()))
            }
            fn resolve_commit(&self, _r: &str) -> SourceResult<String> {
                Err(SourceError::Remote("offline".into()))
            }
            fn fetch(&self, _r: &str) -> SourceResult<Vec<u8>> {
                Err(SourceError::Remote("offline".into()))
            }
        }
        let resolved = resolve(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &Offline,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        assert_eq!(resolved.commit, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn refreshes_mutable_branch() {
        let dir = tempdir("refresh");
        let store = Store::at(dir.clone());
        struct Changing {
            commit: std::sync::Mutex<String>,
            fetches: Cell<usize>,
        }
        impl SourceProvider for Changing {
            fn latest_release(&self) -> SourceResult<String> {
                Ok("v1".into())
            }
            fn versions(&self) -> SourceResult<Vec<String>> {
                Ok(vec!["v1".into()])
            }
            fn resolve_commit(&self, _r: &str) -> SourceResult<String> {
                Ok(self.commit.lock().unwrap().clone())
            }
            fn fetch(&self, _r: &str) -> SourceResult<Vec<u8>> {
                self.fetches.set(self.fetches.get() + 1);
                let mut bytes = Vec::new();
                {
                    let enc =
                        flate2::write::GzEncoder::new(&mut bytes, flate2::Compression::none());
                    let mut b = tar::Builder::new(enc);
                    let mut h = tar::Header::new_gnu();
                    let content = b"hi";
                    h.set_size(content.len() as u64);
                    h.set_mode(0o644);
                    h.set_cksum();
                    b.append_data(&mut h, "root/a.txt", &content[..]).unwrap();
                    let enc = b.into_inner().unwrap();
                    enc.finish().unwrap();
                }
                Ok(bytes)
            }
        }
        let provider = Changing {
            commit: std::sync::Mutex::new("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()),
            fetches: Cell::new(0),
        };
        let r1 = resolve(
            "acme/repo",
            &SourceKind::Branch,
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        assert_eq!(r1.commit, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        *provider.commit.lock().unwrap() = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into();
        let r2 = resolve(
            "acme/repo",
            &SourceKind::Branch,
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        assert_eq!(r2.commit, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        assert_eq!(provider.fetches.get(), 2);
        let _ = fs::remove_dir_all(dir);
    }
}
