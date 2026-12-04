pub mod adoption;
pub(crate) mod runtime;
pub mod scope;

use serde::Serialize;

use crate::Error;
use crate::cli::ScopeArgs;
use ailura_versioning::resolve;
use ailura_versioning::snapshot::{Entry, Snapshot};

/// The standard lives at this path inside the repository.
pub const STANDARD_PATH: &str = ".github";
/// New declarative standards layout.
pub const AILURA_STANDARD_PATH: &str = ".ailura/standards";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Artifact {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

pub fn artifact_from_entry(entry: &Entry) -> Artifact {
    Artifact {
        path: if entry.dir {
            format!("{}/", entry.path)
        } else {
            entry.path.clone()
        },
        kind: if entry.dir { "directory" } else { "file" }.to_string(),
        size: if entry.dir { None } else { Some(entry.size) },
    }
}

pub fn snapshot_from_scope(scope: &ScopeArgs) -> Result<(Snapshot, String), Error> {
    let (transport, store) = runtime::compose(scope.repo())?;
    resolve::snapshot(scope.repo(), &scope.source(), &transport, &store).map_err(Into::into)
}

pub fn split_origin(origin: &str) -> (String, String) {
    if let Some((repo, rev)) = origin.rsplit_once('@') {
        (repo.to_string(), rev.to_string())
    } else {
        (origin.to_string(), String::new())
    }
}
