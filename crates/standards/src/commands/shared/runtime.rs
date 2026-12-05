use crate::Error;
use crate::application::ports::SourceError;
use crate::infrastructure::cache::CacheError;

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

pub(crate) fn map_cache_error(err: CacheError) -> Error {
    match err {
        CacheError::InvalidRepository { value } => Error::Repo { value },
        CacheError::InvalidReference { value } => {
            Error::Remote(format!("invalid reference '{value}'"))
        }
        CacheError::InvalidCommit { value } => {
            Error::Remote(format!("invalid commit id '{value}'"))
        }
        CacheError::Io(e) => Error::Io(e),
    }
}
