use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("invalid repository '{value}': expected owner/name")]
    InvalidRepository { value: String },
    #[error("invalid reference '{value}'")]
    InvalidReference { value: String },
    #[error("invalid commit id '{value}'")]
    InvalidCommit { value: String },
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("invalid repository '{value}': expected owner/name")]
    Repo { value: String },
    #[error(
        "no release found for {repo}: it may not exist, be private, or publish no release yet; use --branch for the current branch state"
    )]
    NoRelease { repo: String },
    #[error(
        "no such version on {repo}: {reference} (the repository may also be missing or private)"
    )]
    NoSuchVersion { repo: String, reference: String },
    #[error("no version number {requested}: {available} versions available")]
    NoVersionNumber { requested: usize, available: usize },
    #[error("remote request failed: {0}")]
    Remote(String),
    #[error("not found on the remote: {path}")]
    NotFound { path: String },
    #[error("{path} is not valid UTF-8 text")]
    NotText { path: String },
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Cache(#[from] CacheError),
}

pub type SourceResult<T> = Result<T, SourceError>;

/// Source provider port (GitHub, etc.). Implementations live in infrastructure.
pub trait SourceProvider {
    fn latest_release(&self) -> SourceResult<String>;
    fn versions(&self) -> SourceResult<Vec<String>>;
    fn resolve_commit(&self, reference: &str) -> SourceResult<String>;
    fn fetch(&self, reference: &str) -> SourceResult<Vec<u8>>;
}

/// Repository-scoped cache port.
pub trait RepositoryCache {
    fn cached_with_commit(&self, reference: &str) -> SourceResult<Option<(PathBuf, String)>>;
    fn object(&self, commit: &str) -> SourceResult<Option<PathBuf>>;
    fn publish(&self, commit: &str, tarball: &[u8]) -> SourceResult<PathBuf>;
    fn remember(&self, reference: &str, commit: &str) -> SourceResult<()>;
    fn installed(&self) -> SourceResult<Vec<String>>;
    fn root_label(&self) -> String;
}

/// Factory for repository cache and disposable acquisitions.
pub trait CacheStore {
    fn for_repository(&self, repo: &str) -> SourceResult<Box<dyn RepositoryCache>>;
    fn disposable(&self) -> SourceResult<Box<dyn RepositoryCache>>;
    fn root_label(&self) -> String;
}

/// Snapshot reader port for inspection use cases.
pub trait SnapshotReader {
    fn origin(&self) -> &str;
    fn is_dir(&self, path: &str) -> bool;
    fn list(&self, path: &str) -> SourceResult<Vec<SnapshotEntry>>;
    fn read_bytes(&self, path: &str) -> SourceResult<Vec<u8>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotEntry {
    pub path: String,
    pub dir: bool,
    pub size: u64,
}

/// Opens source provider and cache store for a repository.
pub trait SourcesGateway: Send + Sync {
    fn snapshot_reader(&self, snapshot: &SnapshotLocation) -> Box<dyn SnapshotReader>;
    fn source_provider(&self, repo: &str) -> SourceResult<Box<dyn SourceProvider>>;
    fn cache_store(&self) -> SourceResult<Box<dyn CacheStore>>;
}

// Immutable snapshot location. Only infrastructure opens or reads it.
#[derive(Debug, Clone)]
pub struct SnapshotLocation {
    origin: String,
    root: PathBuf,
}

impl SnapshotLocation {
    pub fn new(origin: impl Into<String>, root: PathBuf) -> Self {
        Self {
            origin: origin.into(),
            root,
        }
    }
    pub fn origin(&self) -> &str {
        &self.origin
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
}
