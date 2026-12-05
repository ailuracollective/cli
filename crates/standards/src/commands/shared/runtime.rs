use crate::Error;
use crate::application::ports::SourceError;
use crate::infrastructure::cache::Store;
use crate::infrastructure::github::sources::{GitHubSource, ReqwestRunner};

/// Wires the real remote and the user's store for one command invocation.
pub(crate) fn compose(repo: &str) -> Result<(GitHubSource<ReqwestRunner>, Store), Error> {
    let gh = GitHubSource::new(repo).map_err(map_source_error)?;
    let store = Store::open().map_err(map_cache_error)?;
    Ok((gh, store))
}

pub(crate) fn map_source_error(err: SourceError) -> Error {
    match err {
        SourceError::Repo { value } => Error::Repo { value },
        SourceError::NoRelease { repo } => Error::NoRelease { repo },
        SourceError::NoSuchVersion { repo, reference } => Error::NoSuchVersion { repo, reference },
        SourceError::NoVersionNumber {
            requested,
            available,
        } => Error::NoVersionNumber {
            requested,
            available,
        },
        SourceError::Remote(msg) => Error::Remote(msg),
        SourceError::NotFound { path } => Error::NotFound { path },
        SourceError::NotText { path } => Error::NotText { path },
        SourceError::Io(e) => Error::Io(e),
        SourceError::Cache(e) => map_cache_error(e),
    }
}

pub(crate) fn map_cache_error(err: crate::infrastructure::cache::CacheError) -> Error {
    match err {
        crate::infrastructure::cache::CacheError::InvalidRepository { value } => {
            Error::Repo { value }
        }
        crate::infrastructure::cache::CacheError::InvalidReference { value } => {
            Error::Remote(format!("invalid reference '{value}'"))
        }
        crate::infrastructure::cache::CacheError::InvalidCommit { value } => {
            Error::Remote(format!("invalid commit id '{value}'"))
        }
        crate::infrastructure::cache::CacheError::Io(e) => Error::Io(e),
    }
}
