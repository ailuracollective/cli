mod effective;
mod local;
mod manifest;
mod protect;
mod remote;

pub use effective::{case_mismatches, detect_collisions, effective_labels, unmanaged_label_names};
pub use local::{LabelOverride, LocalConfig, OverrideField, parse_local_config};
pub use manifest::{load_canonical_labels, parse_manifest, render_yaml};
pub use protect::{deletion_limit, deletion_plan, deletion_threshold_exceeded};
pub use remote::{delete_unmanaged_with_keep, list_remote_labels, sync};

use serde::{Deserialize, Serialize};

pub const AILURA_MARKER: &str = "[Ailura]";
pub const AILURA_CUSTOM_MARKER: &str = "[Ailura][*]";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: String,
    pub description: String,
}

impl Label {
    pub fn is_ailura(&self) -> bool {
        self.description.contains(AILURA_MARKER)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    Created,
    Updated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedLabel {
    pub name: String,
    pub action: SyncAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelFailure {
    pub name: String,
    pub reason: String,
    pub systemic: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub synced: Vec<SyncedLabel>,
    pub failed: Vec<LabelFailure>,
}

impl SyncReport {
    pub fn systemic_failure(&self) -> bool {
        self.failed.iter().any(|failure| failure.systemic)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeleteReport {
    pub planned: Vec<String>,
    pub protected: Vec<String>,
    pub deleted: Vec<String>,
    pub failed: Vec<LabelFailure>,
}

impl DeleteReport {
    pub fn systemic_failure(&self) -> bool {
        self.failed.iter().any(|failure| failure.systemic)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseMismatch {
    pub remote: String,
    pub canonical: String,
}

impl From<ailura_versioning::Error> for Error {
    fn from(err: ailura_versioning::Error) -> Self {
        match err {
            ailura_versioning::Error::NotFound { path } => Self::LabelManifest {
                reason: format!("not found: {path}"),
            },
            ailura_versioning::Error::NotText { path } => Self::LabelManifest {
                reason: format!("not utf-8: {path}"),
            },
            ailura_versioning::Error::Io(e) => Self::Io(e),
            other => Self::LabelManifest {
                reason: other.to_string(),
            },
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("label manifest is invalid: {reason}")]
    LabelManifest { reason: String },

    #[error("invalid .github/standards.local.yml: {reason}")]
    LabelLocal { reason: String },

    #[error("failed to list labels for {repo}: {reason}")]
    LabelList { repo: String, reason: String },

    #[error("{count} label operation(s) failed; see the failure details above")]
    LabelOperationsFailed { count: usize },

    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

pub fn local_error(reason: impl Into<String>) -> Error {
    Error::LabelLocal {
        reason: reason.into(),
    }
}
