pub mod adoption;
pub(crate) mod runtime;
pub mod scope;

use serde::Serialize;

use crate::Error;
use crate::application::sources::{self, CachePolicy, SourceKind};
use crate::cli::ScopeArgs;
use crate::infrastructure::cache::{Entry, Snapshot};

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
    let source = to_source_kind(&scope.source());
    let resolved = sources::resolve(
        scope.repo(),
        &source,
        &transport,
        &store,
        CachePolicy::ReadWrite,
    )
    .map_err(runtime::map_source_error)?;
    Ok((resolved.snapshot, resolved.reference))
}

pub fn to_source_kind(source: &ailura_standard::domain::source::Source) -> SourceKind {
    match source {
        ailura_standard::domain::source::Source::LatestRelease => SourceKind::LatestRelease,
        ailura_standard::domain::source::Source::Branch => SourceKind::Branch,
        ailura_standard::domain::source::Source::Rev(v) => SourceKind::Rev(v.clone()),
    }
}

pub fn split_origin(origin: &str) -> (String, String) {
    if let Some((repo, rev)) = origin.rsplit_once('@') {
        (repo.to_string(), rev.to_string())
    } else {
        (origin.to_string(), String::new())
    }
}
