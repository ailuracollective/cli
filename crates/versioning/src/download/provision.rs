use std::path::PathBuf;

use crate::Error;
use crate::store::{RepositoryStore, is_commit};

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

