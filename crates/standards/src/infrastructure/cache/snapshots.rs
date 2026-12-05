use std::io;
use std::path::PathBuf;

use crate::Error;
use crate::application::ports::{SnapshotEntry, SnapshotReader, SourceError, SourceResult};

pub use crate::infrastructure::cache::snapshot_files::Entry;

#[derive(Debug, Clone)]
pub struct Snapshot(crate::infrastructure::cache::snapshot_files::Snapshot);

impl Snapshot {
    pub fn new(origin: impl Into<String>, root: PathBuf) -> Self {
        Self(crate::infrastructure::cache::snapshot_files::Snapshot::new(
            origin, root,
        ))
    }
    pub fn origin(&self) -> &str {
        self.0.origin()
    }
    pub fn root(&self) -> &std::path::Path {
        self.0.root()
    }
    pub fn is_dir(&self, path: &str) -> bool {
        self.0.is_dir(path)
    }
    pub fn exists(&self, path: &str) -> bool {
        self.0.exists(path)
    }
    pub fn walk(&self, path: &str) -> Result<Vec<String>, Error> {
        self.0.walk(path).map_err(map_err)
    }
    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>, Error> {
        self.0.read_bytes(path).map_err(map_err)
    }
    pub fn read(&self, path: &str) -> Result<String, Error> {
        self.0.read(path).map_err(map_err)
    }
    pub fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        self.0.list(path).map_err(map_err)
    }
    pub fn inner(&self) -> &crate::infrastructure::cache::snapshot_files::Snapshot {
        &self.0
    }
}

impl SnapshotReader for Snapshot {
    fn origin(&self) -> &str {
        Snapshot::origin(self)
    }
    fn is_dir(&self, path: &str) -> bool {
        Snapshot::is_dir(self, path)
    }
    fn list(&self, path: &str) -> SourceResult<Vec<SnapshotEntry>> {
        let entries = Snapshot::list(self, path).map_err(map_source_err)?;
        Ok(entries
            .into_iter()
            .map(|e| SnapshotEntry {
                path: e.path,
                dir: e.dir,
                size: e.size,
            })
            .collect())
    }
    fn read_bytes(&self, path: &str) -> SourceResult<Vec<u8>> {
        Snapshot::read_bytes(self, path).map_err(map_source_err)
    }
}

fn map_err(err: io::Error) -> Error {
    if err.kind() == io::ErrorKind::NotFound {
        let msg = err.to_string();
        let path = msg.strip_prefix("not found: ").unwrap_or("").to_string();
        return Error::NotFound { path };
    }
    if err.kind() == io::ErrorKind::InvalidData {
        let msg = err.to_string();
        let path = msg.strip_prefix("not utf-8: ").unwrap_or("").to_string();
        return Error::NotText { path };
    }
    Error::Io(err)
}

fn map_source_err(err: Error) -> SourceError {
    match err {
        Error::NotFound { path } => SourceError::NotFound { path },
        Error::NotText { path } => SourceError::NotText { path },
        Error::Io(e) => SourceError::Io(e),
        Error::Remote(msg) => SourceError::Remote(msg),
        other => SourceError::Remote(other.to_string()),
    }
}
