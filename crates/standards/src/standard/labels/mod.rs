//! Label model and synchronization for the Ailura standard.
//!
//! Our labels are the ones whose description carries the `[Ailura]` marker.
//! That marker is the contract: it lets a sync tell organization labels apart
//! from labels a repository defined on its own.

mod effective;
mod local;
mod manifest;
mod protect;
mod remote;

pub use effective::{case_mismatches, effective_labels, unmanaged_label_names};
pub use local::{LocalConfig, OverrideField, load_local_config};
pub use manifest::parse_manifest;
pub use protect::{deletion_limit, deletion_plan, deletion_threshold_exceeded};
pub use remote::{delete_unmanaged_with_keep, list_remote_labels, sync};

use serde::{Deserialize, Serialize};

/// The marker that identifies a label as part of the Ailura standard.
pub const AILURA_MARKER: &str = "[Ailura]";

/// Marker added to repo-customized Ailura extensions when they lack one.
pub const AILURA_CUSTOM_MARKER: &str = "[Ailura][*]";

/// Repository-local label customizations, relative to the repository root.
pub const LOCAL_CONFIG_PATH: &str = ".github/standards.local.yml";

/// A GitHub label as declared in a labels manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: String,
    pub description: String,
}

impl Label {
    /// Whether this label belongs to the Ailura standard.
    pub fn is_ailura(&self) -> bool {
        self.description.contains(AILURA_MARKER)
    }
}

/// Outcome of syncing one label to GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    Created,
    Updated,
}

/// A label that was synced, and what happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedLabel {
    pub name: String,
    pub action: SyncAction,
}

/// A label operation that failed during sync or deletion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelFailure {
    pub name: String,
    pub reason: String,
    pub systemic: bool,
}

/// Best-effort result of syncing labels.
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

/// Best-effort result of planning or executing unmanaged-label deletion.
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

/// A remote label whose capitalization differs from its canonical managed name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseMismatch {
    pub remote: String,
    pub canonical: String,
}

pub(crate) fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

pub(crate) fn local_error(reason: impl Into<String>) -> crate::Error {
    crate::Error::LabelLocal {
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{AILURA_MARKER, Label, SyncAction};

    fn label(name: &str, description: &str) -> Label {
        Label {
            name: name.to_string(),
            color: "0E8A16".to_string(),
            description: description.to_string(),
        }
    }

    #[test]
    fn identifies_ailura_labels_by_description_marker() {
        let ours = label("type:bug", "[Ailura] Something is broken.");
        let theirs = label("bug", "Something isn't working");

        assert!(ours.is_ailura());
        assert!(!theirs.is_ailura());
    }

    #[test]
    fn sync_action_reports_created_and_updated() {
        assert_ne!(SyncAction::Created, SyncAction::Updated);
        assert_eq!(AILURA_MARKER, "[Ailura]");
    }
}
