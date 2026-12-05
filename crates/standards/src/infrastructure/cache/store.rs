use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::archive;

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("invalid repository '{value}': expected owner/name")]
    InvalidRepository { value: String },
    #[error("invalid reference '{value}'")]
    InvalidReference { value: String },
    #[error("invalid commit id '{value}'")]
    InvalidCommit { value: String },
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// Local store of materialized standard versions.
#[derive(Debug, Clone)]
pub struct Store {
    versions: PathBuf,
}

impl Store {
    /// The user's store, at the location the platform reports.
    pub fn open() -> Result<Self, CacheError> {
        Ok(Self::at(versions_root()?))
    }

    pub fn at(versions: PathBuf) -> Self {
        Self { versions }
    }

    pub fn root(&self) -> &Path {
        &self.versions
    }

    pub fn for_repository(&self, repo: &str) -> Result<RepositoryStore, CacheError> {
        let (owner, name) = repository_parts(repo)?;
        let root = self
            .versions
            .join(".repositories-v1")
            .join(encode(&owner.to_ascii_lowercase()))
            .join(encode(&name.to_ascii_lowercase()));
        Ok(RepositoryStore { root })
    }

    /// Disposable store for dry-run acquisitions (no persistent writes to the user store).
    pub fn disposable_store() -> Result<RepositoryStore, CacheError> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir().join(format!(
            "ailura-dry-run-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&base)?;
        Ok(RepositoryStore { root: base })
    }
}

impl crate::application::ports::CacheStore for Store {
    fn for_repository(
        &self,
        repo: &str,
    ) -> crate::application::ports::SourceResult<Box<dyn crate::application::ports::RepositoryCache>>
    {
        Ok(Box::new(Store::for_repository(self, repo)?))
    }

    fn disposable(
        &self,
    ) -> crate::application::ports::SourceResult<Box<dyn crate::application::ports::RepositoryCache>>
    {
        Ok(Box::new(Store::disposable_store()?))
    }

    fn root_label(&self) -> String {
        self.root().display().to_string()
    }
}

impl Store {
    fn publish(
        &self,
        reference: &str,
        tarball: &[u8],
        replace: bool,
    ) -> Result<PathBuf, CacheError> {
        validate_reference(reference)?;
        let target = self.versions.join(reference);
        let staging = staging_dir(&self.versions)?;

        if let Err(err) = archive::extract_tar_gz(tarball, &staging) {
            let _ = fs::remove_dir_all(&staging);
            return Err(CacheError::Io(err));
        }

        if replace && target.is_dir() {
            let _ = fs::remove_dir_all(&target);
        }

        // Same filesystem, so this is the atomic step that publishes the version.
        match fs::rename(&staging, &target) {
            Ok(()) => Ok(target),
            Err(err) => {
                let _ = fs::remove_dir_all(&staging);
                if target.is_dir() {
                    // Another process won the race; its copy is as good as ours.
                    Ok(target)
                } else {
                    Err(CacheError::Io(err))
                }
            }
        }
    }
}

/// A repository's immutable snapshots and local aliases for the refs users name.
#[derive(Debug, Clone)]
pub struct RepositoryStore {
    root: PathBuf,
}

const REF_CHUNK_LEN: usize = 120;

impl RepositoryStore {
    pub fn installed(&self) -> Result<Vec<String>, CacheError> {
        let mut references = Vec::new();
        self.collect_refs(&self.root.join("refs"), "", &mut references)?;
        references.sort();
        Ok(references)
    }

    fn collect_refs(
        &self,
        directory: &Path,
        prefix: &str,
        references: &mut Vec<String>,
    ) -> Result<(), CacheError> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err.into()),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if let Some(chunk) = name.strip_prefix("d-").filter(|s| s.len() == REF_CHUNK_LEN) {
                    self.collect_refs(&entry.path(), &format!("{prefix}{chunk}"), references)?;
                }
            } else if kind.is_file() {
                let Some(reference) = decode(&format!("{prefix}{name}")) else {
                    continue;
                };
                if self.cached(&reference)?.is_some() {
                    references.push(reference);
                }
            }
        }
        Ok(())
    }

    fn alias_path(&self, reference: &str) -> Result<PathBuf, CacheError> {
        validate_reference(reference)?;
        // Split the reversible encoding so long refs don't exceed NAME_MAX.
        let mut path = self.root.join("refs");
        let encoded = encode(reference);
        let mut rest = encoded.as_str();
        while rest.len() > REF_CHUNK_LEN {
            let (chunk, remainder) = rest.split_at(REF_CHUNK_LEN);
            path.push(format!("d-{chunk}"));
            rest = remainder;
        }
        Ok(path.join(rest))
    }

    pub fn cached(&self, reference: &str) -> Result<Option<PathBuf>, CacheError> {
        Ok(self.cached_with_commit(reference)?.map(|(path, _)| path))
    }

    pub fn cached_with_commit(
        &self,
        reference: &str,
    ) -> Result<Option<(PathBuf, String)>, CacheError> {
        let alias = self.alias_path(reference)?;
        match fs::read_to_string(alias) {
            Ok(commit) => {
                let commit = commit.trim().to_ascii_lowercase();
                Ok(self.object(&commit)?.map(|path| (path, commit)))
            }
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    pub fn object(&self, commit: &str) -> Result<Option<PathBuf>, CacheError> {
        if !is_commit(commit) {
            return Ok(None);
        }
        let path = self.root.join("objects").join(commit);
        Ok(path
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_dir())
            .map(|_| path))
    }

    pub fn publish(&self, commit: &str, tarball: &[u8]) -> Result<PathBuf, CacheError> {
        if !is_commit(commit) {
            return Err(CacheError::InvalidCommit {
                value: commit.to_string(),
            });
        }
        Store::at(self.root.join("objects")).publish(commit, tarball, false)
    }

    pub fn remember(&self, reference: &str, commit: &str) -> Result<(), CacheError> {
        if !is_commit(commit) {
            return Err(CacheError::InvalidCommit {
                value: commit.to_string(),
            });
        }
        let alias = self.alias_path(reference)?;
        let staging = staging_dir(alias.parent().expect("alias has a parent"))?;
        let staged_ref = staging.join("ref");
        let result = fs::write(&staged_ref, commit).and_then(|()| fs::rename(staged_ref, &alias));
        let _ = fs::remove_dir_all(staging);
        result.map_err(CacheError::from)
    }
}

pub fn is_commit(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn repository_parts(repo: &str) -> Result<(&str, &str), CacheError> {
    repo.split_once('/')
        .filter(|(owner, name)| {
            is_repo_segment(owner) && is_repo_segment(name) && *name != "." && *name != ".."
        })
        .ok_or_else(|| CacheError::InvalidRepository { value: repo.into() })
}

fn is_repo_segment(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn validate_reference(reference: &str) -> Result<(), CacheError> {
    if reference.is_empty()
        || reference == "."
        || reference == ".."
        || reference.contains('\0')
        || reference.contains('/')
        || reference.contains('\\')
    {
        return Err(CacheError::InvalidReference {
            value: reference.to_string(),
        });
    }
    Ok(())
}

// Hex keeps names reversible and distinct even on case-insensitive filesystems.
fn encode(value: &str) -> String {
    use std::fmt::Write;
    value.bytes().fold(String::from("x"), |mut encoded, byte| {
        let _ = write!(encoded, "{byte:02x}");
        encoded
    })
}

fn decode(value: &str) -> Option<String> {
    let value = value.strip_prefix('x')?.as_bytes();
    if value.len() % 2 != 0 {
        return None;
    }
    let bytes: Option<Vec<_>> = value
        .chunks_exact(2)
        .map(|pair| {
            let high = char::from(pair[0]).to_digit(16)?;
            let low = char::from(pair[1]).to_digit(16)?;
            Some(((high << 4) | low) as u8)
        })
        .collect();
    String::from_utf8(bytes?).ok()
}

impl crate::application::ports::RepositoryCache for RepositoryStore {
    fn cached_with_commit(
        &self,
        reference: &str,
    ) -> crate::application::ports::SourceResult<Option<(PathBuf, String)>> {
        RepositoryStore::cached_with_commit(self, reference).map_err(Into::into)
    }

    fn object(&self, commit: &str) -> crate::application::ports::SourceResult<Option<PathBuf>> {
        RepositoryStore::object(self, commit).map_err(Into::into)
    }

    fn publish(
        &self,
        commit: &str,
        tarball: &[u8],
    ) -> crate::application::ports::SourceResult<PathBuf> {
        RepositoryStore::publish(self, commit, tarball).map_err(Into::into)
    }

    fn remember(
        &self,
        reference: &str,
        commit: &str,
    ) -> crate::application::ports::SourceResult<()> {
        RepositoryStore::remember(self, reference, commit).map_err(Into::into)
    }

    fn installed(&self) -> crate::application::ports::SourceResult<Vec<String>> {
        RepositoryStore::installed(self).map_err(Into::into)
    }

    fn root_label(&self) -> String {
        self.root.display().to_string()
    }
}
fn staging_dir(parent: &Path) -> Result<PathBuf, CacheError> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fs::create_dir_all(parent)?;
    loop {
        let staging = parent.join(format!(
            ".staging-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&staging) {
            Ok(()) => return Ok(staging),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
        }
    }
}

/// `<config>/ailura/standards/versions`, from `$XDG_CONFIG_HOME` or `$HOME/.config`.
pub fn versions_root() -> Result<PathBuf, CacheError> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    versions_root_in(config_home.as_deref(), home.as_deref())
}

fn versions_root_in(
    config_home: Option<&Path>,
    home: Option<&Path>,
) -> Result<PathBuf, CacheError> {
    let base = match config_home {
        Some(config_home) => config_home.to_path_buf(),
        None => match home {
            Some(home) => home.join(".config"),
            None => {
                return Err(CacheError::Io(io::Error::new(
                    io::ErrorKind::NotFound,
                    "cannot locate the config directory: neither XDG_CONFIG_HOME nor HOME is set",
                )));
            }
        },
    };
    Ok(base.join(".ailura").join("standards").join("versions"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ailura-store-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tarball(file: &str, content: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let encoder = GzEncoder::new(&mut bytes, Compression::none());
            let mut builder = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("root/{file}"), content)
                .unwrap();
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }
        bytes
    }

    #[test]
    fn publishes_and_reads_cached_object() {
        let dir = tempdir("cache");
        let store = Store::at(dir.clone()).for_repository("acme/repo").unwrap();
        let commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let path = store.publish(commit, &tarball("a.txt", b"hi")).unwrap();
        assert!(path.join("a.txt").is_file());
        let cached = store.cached_with_commit("v1.0.0").unwrap();
        assert!(cached.is_none());
        store.remember("v1.0.0", commit).unwrap();
        let (p, c) = store.cached_with_commit("v1.0.0").unwrap().unwrap();
        assert_eq!(c, commit);
        assert_eq!(p, path);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_invalid_commit() {
        let dir = tempdir("badcommit");
        let store = Store::at(dir.clone()).for_repository("acme/repo").unwrap();
        let err = store
            .publish("not-a-commit", &tarball("a.txt", b"hi"))
            .unwrap_err();
        assert!(matches!(err, CacheError::InvalidCommit { .. }));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn separates_repositories() {
        let dir = tempdir("ns");
        let s1 = Store::at(dir.clone()).for_repository("acme/one").unwrap();
        let s2 = Store::at(dir.clone()).for_repository("acme/two").unwrap();
        let commit = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        s1.publish(commit, &tarball("a.txt", b"one")).unwrap();
        s1.remember("v1", commit).unwrap();
        assert!(s2.cached_with_commit("v1").unwrap().is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_archive_does_not_publish() {
        let dir = tempdir("corrupt");
        let store = Store::at(dir.clone()).for_repository("acme/repo").unwrap();
        let commit = "cccccccccccccccccccccccccccccccccccccccc";
        let err = store.publish(commit, b"not a tarball").unwrap_err();
        assert!(matches!(err, CacheError::Io(_)));
        assert!(store.object(commit).unwrap().is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_publish_keeps_existing_object() {
        let dir = tempdir("keep");
        let store = Store::at(dir.clone()).for_repository("acme/repo").unwrap();
        let commit = "dddddddddddddddddddddddddddddddddddddddd";
        let path = store.publish(commit, &tarball("a.txt", b"ok")).unwrap();
        let path2 = store.publish(commit, &tarball("a.txt", b"ok")).unwrap();
        assert_eq!(path, path2);
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), "ok");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_invalid_reference() {
        let dir = tempdir("badref");
        let store = Store::at(dir.clone()).for_repository("acme/repo").unwrap();
        let err = store
            .remember("../evil", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .unwrap_err();
        assert!(matches!(err, CacheError::InvalidReference { .. }));
        let _ = fs::remove_dir_all(dir);
    }
}
