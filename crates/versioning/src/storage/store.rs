use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::Error;
use crate::archive;

/// Local store of materialized standard versions.
///
/// The store is mechanism only: it knows where versions live and how to write
/// one. Whether a version must be fetched is [`crate::provision::ensure`]'s job.
pub struct Store {
    versions: PathBuf,
}

impl Store {
    /// The user's store, at the location the platform reports.
    pub fn open() -> Result<Self, Error> {
        Ok(Self::at(versions_root()?))
    }

    pub fn at(versions: PathBuf) -> Self {
        Self { versions }
    }

    pub fn root(&self) -> &Path {
        &self.versions
    }

    pub fn for_repository(&self, repo: &str) -> Result<RepositoryStore, Error> {
        let (owner, name) = crate::source::repository_parts(repo)?;
        let root = self
            .versions
            .join(".repositories-v1")
            .join(encode(&owner.to_ascii_lowercase()))
            .join(encode(&name.to_ascii_lowercase()));
        Ok(RepositoryStore { root })
    }

    fn publish(&self, reference: &str, tarball: &[u8], replace: bool) -> Result<PathBuf, Error> {
        let target = self.versions.join(reference);
        let staging = staging_dir(&self.versions)?;

        if let Err(err) = archive::extract(tarball, &staging) {
            let _ = fs::remove_dir_all(&staging);
            return Err(err);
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
                    Err(Error::Io(err))
                }
            }
        }
    }
}

/// A repository's immutable snapshots and local aliases for the refs users name.
pub struct RepositoryStore {
    root: PathBuf,
}

const REF_CHUNK_LEN: usize = 120;

impl RepositoryStore {
    pub fn installed(&self) -> Result<Vec<String>, Error> {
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
    ) -> Result<(), Error> {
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

    fn alias_path(&self, reference: &str) -> PathBuf {
        // Split the reversible encoding so long refs don't exceed NAME_MAX.
        let mut path = self.root.join("refs");
        let encoded = encode(reference);
        let mut rest = encoded.as_str();
        while rest.len() > REF_CHUNK_LEN {
            let (chunk, remainder) = rest.split_at(REF_CHUNK_LEN);
            path.push(format!("d-{chunk}"));
            rest = remainder;
        }
        path.join(rest)
    }

    pub fn cached(&self, reference: &str) -> Result<Option<PathBuf>, Error> {
        Ok(self.cached_with_commit(reference)?.map(|(path, _)| path))
    }

    pub fn cached_with_commit(
        &self,
        reference: &str,
    ) -> Result<Option<(PathBuf, String)>, Error> {
        match fs::read_to_string(self.alias_path(reference)) {
            Ok(commit) => {
                let commit = commit.trim().to_ascii_lowercase();
                Ok(self.object(&commit).map(|path| (path, commit)))
            }
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    pub fn object(&self, commit: &str) -> Option<PathBuf> {
        if !is_commit(commit) {
            return None;
        }
        let path = self.root.join("objects").join(commit);
        path.symlink_metadata().ok()?.is_dir().then_some(path)
    }

    pub fn publish(&self, commit: &str, tarball: &[u8]) -> Result<PathBuf, Error> {
        debug_assert!(is_commit(commit));
        Store::at(self.root.join("objects")).publish(commit, tarball, false)
    }

    pub fn remember(&self, reference: &str, commit: &str) -> Result<(), Error> {
        let alias = self.alias_path(reference);
        let staging = staging_dir(alias.parent().expect("alias has a parent"))?;
        let staged_ref = staging.join("ref");
        let result = fs::write(&staged_ref, commit).and_then(|()| fs::rename(staged_ref, alias));
        let _ = fs::remove_dir_all(staging);
        result.map_err(Error::from)
    }
}

pub fn is_commit(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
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

fn staging_dir(parent: &Path) -> Result<PathBuf, Error> {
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
pub fn versions_root() -> Result<PathBuf, Error> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home = std::env::var_os("HOME").map(PathBuf::from);

    versions_root_in(config_home.as_deref(), home.as_deref())
}

fn versions_root_in(config_home: Option<&Path>, home: Option<&Path>) -> Result<PathBuf, Error> {
    let base = match config_home {
        Some(config_home) => config_home.to_path_buf(),
        None => match home {
            Some(home) => home.join(".config"),
            None => return Err(Error::NoConfigHome),
        },
    };

    Ok(base.join(".ailura").join("standards").join("versions"))
}

