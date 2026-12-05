use std::path::PathBuf;

use crate::application::ports::{
    CacheStore, RepositoryCache, SourceError, SourceProvider, SourceResult,
};
use crate::infrastructure::cache::{Snapshot, Store};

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
    /// are fetched into a disposable cache.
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
    let repo_store = store.for_repository(repo)?;
    let disposable;
    let cache_store: &dyn RepositoryCache = &repo_store;
    let disposable_store: Option<&dyn RepositoryCache> = match cache {
        CachePolicy::ReadWrite => None,
        CachePolicy::ReadOnly => {
            disposable = Store::disposable_store()?;
            Some(&disposable)
        }
    };
    let (path, commit) = ensure(
        provider,
        cache_store,
        disposable_store,
        &reference,
        source.is_mutable(),
    )?;
    Ok(Resolved {
        snapshot: Snapshot::new(format!("{repo}@{reference}"), path),
        reference,
        commit,
    })
}

/// Port-based resolve used by migrated commands.
pub fn resolve_with_ports(
    repo: &str,
    source: &SourceKind,
    provider: &dyn SourceProvider,
    store: &dyn CacheStore,
    cache: CachePolicy,
) -> SourceResult<Resolved> {
    let reference = reference(provider, source)?;
    let repo_store = store.for_repository(repo)?;
    let disposable = match cache {
        CachePolicy::ReadWrite => None,
        CachePolicy::ReadOnly => Some(store.disposable()?),
    };
    let (path, commit) = ensure(
        provider,
        repo_store.as_ref(),
        disposable.as_deref(),
        &reference,
        source.is_mutable(),
    )?;
    Ok(Resolved {
        snapshot: Snapshot::new(format!("{repo}@{reference}"), path),
        reference,
        commit,
    })
}

fn ensure(
    provider: &dyn SourceProvider,
    store: &dyn RepositoryCache,
    disposable: Option<&dyn RepositoryCache>,
    reference: &str,
    refresh: bool,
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
        if disposable.is_none() {
            store.remember(reference, &commit)?;
        }
        return Ok((path, commit));
    }

    let tarball = provider.fetch(&commit)?;
    let path = if let Some(disposable) = disposable {
        disposable.publish(&commit, &tarball)?
    } else {
        let path = store.publish(&commit, &tarball)?;
        store.remember(reference, &commit)?;
        path
    };
    Ok((path, commit))
}

pub fn is_commit(value: &str) -> bool {
    crate::infrastructure::cache::store::is_commit(value)
}

pub fn looks_like_constraint(selector: &str) -> bool {
    ailura_standard::domain::version::looks_like_constraint(selector)
}

pub fn select_matching_version(selector: &str, versions: &[String]) -> Option<String> {
    ailura_standard::domain::version::select_matching_version(selector, versions)
}

// --- versions use cases (typed data, no CLI/terminal) ---

#[derive(Debug, Clone, serde::Serialize)]
pub struct LocalVersion {
    pub version: String,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LocalVersions {
    pub repository: String,
    pub root: String,
    pub versions: Vec<LocalVersion>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RemoteVersion {
    pub number: usize,
    pub version: String,
    pub downloaded: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RemoteVersions {
    pub repository: String,
    pub versions: Vec<RemoteVersion>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DownloadedVersion {
    pub version: String,
    pub path: String,
    pub commit: String,
    pub downloaded: bool,
}

pub fn list_local_versions(store: &dyn CacheStore, repo: &str) -> SourceResult<LocalVersions> {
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
    Ok(LocalVersions {
        repository: repo.to_string(),
        root: store.root_label(),
        versions: items,
    })
}

pub fn list_remote_versions(
    provider: &dyn SourceProvider,
    store: &dyn CacheStore,
    repo: &str,
) -> SourceResult<RemoteVersions> {
    let repo_store = store.for_repository(repo)?;
    let versions = provider.versions()?;
    let mut items = Vec::new();
    for (index, version) in versions.iter().enumerate() {
        let downloaded = repo_store.cached_with_commit(version)?.is_some();
        items.push(RemoteVersion {
            number: index + 1,
            version: version.clone(),
            downloaded,
        });
    }
    Ok(RemoteVersions {
        repository: repo.to_string(),
        versions: items,
    })
}

pub fn download_version(
    provider: &dyn SourceProvider,
    store: &dyn CacheStore,
    repo: &str,
    requested: &str,
    refresh: bool,
) -> SourceResult<DownloadedVersion> {
    let repo_store = store.for_repository(repo)?;
    let reference = match requested.parse::<usize>() {
        Ok(number) => {
            let versions = provider.versions()?;
            if number == 0 || number > versions.len() {
                return Err(SourceError::NoVersionNumber {
                    requested: number,
                    available: versions.len(),
                });
            }
            versions[number - 1].clone()
        }
        Err(_) => requested.to_string(),
    };
    if !refresh {
        if let Some((path, commit)) = repo_store.cached_with_commit(&reference)? {
            return Ok(DownloadedVersion {
                version: reference,
                path: path.display().to_string(),
                commit,
                downloaded: false,
            });
        }
    }
    let commit = provider.resolve_commit(&reference)?.to_ascii_lowercase();
    if !is_commit(&commit) {
        return Err(SourceError::Remote(
            "remote returned an invalid commit ID".into(),
        ));
    }
    let downloaded;
    let path = if let Some(path) = repo_store.object(&commit)? {
        downloaded = false;
        path
    } else {
        let tarball = provider.fetch(&commit)?;
        let path = repo_store.publish(&commit, &tarball)?;
        downloaded = true;
        path
    };
    repo_store.remember(&reference, &commit)?;
    let _ = repo;
    Ok(DownloadedVersion {
        version: reference,
        path: path.display().to_string(),
        commit,
        downloaded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::{RepositoryCache, SourceResult};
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

    struct FakeStore {
        root: PathBuf,
    }
    impl FakeStore {
        fn new(name: &str) -> Self {
            Self {
                root: tempdir(name),
            }
        }
    }
    impl CacheStore for FakeStore {
        fn for_repository(&self, repo: &str) -> SourceResult<Box<dyn RepositoryCache>> {
            let store = Store::at(self.root.clone());
            Ok(Box::new(store.for_repository(repo)?))
        }
        fn disposable(&self) -> SourceResult<Box<dyn RepositoryCache>> {
            Ok(Box::new(Store::disposable_store()?))
        }
        fn root_label(&self) -> String {
            self.root.display().to_string()
        }
    }

    #[test]
    fn dry_run_does_not_persist_cache() {
        let store = FakeStore::new("dry");
        let provider = FakeProvider::new("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let resolved = resolve_with_ports(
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
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn fetches_once_per_immutable_commit() {
        let store = FakeStore::new("once");
        let provider = FakeProvider::new("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let _ = resolve_with_ports(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        let _ = resolve_with_ports(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        assert_eq!(provider.fetches.get(), 1);
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn cached_read_works_offline_after_first_fetch() {
        let store = FakeStore::new("offline");
        let provider = FakeProvider::new("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let _ = resolve_with_ports(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &provider,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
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
        let resolved = resolve_with_ports(
            "acme/repo",
            &SourceKind::Rev("v1.0.0".into()),
            &Offline,
            &store,
            CachePolicy::ReadWrite,
        )
        .unwrap();
        assert_eq!(resolved.commit, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let _ = fs::remove_dir_all(&store.root);
    }
}
