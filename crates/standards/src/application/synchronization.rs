use std::path::PathBuf;

use crate::application::labels::{self, DeleteReport, Label, LocalConfig, SyncAction, SyncReport};
use serde::Serialize;

use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTarget {
    Current,
    Named,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRepo {
    pub repo: String,
    pub load_local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetDecision {
    Use(TargetRepo),
    Ask { named: String, current: String },
}

/// Remote port: reads inventory and executes only authorized operations.
pub trait SyncRemotePort: Send + Sync {
    fn list(&self, repo: &str) -> Result<Vec<String>, Error>;
    fn sync(&self, repo: &str, labels: &[Label], remote: &[String]) -> SyncReport;
    /// Execute deletion only for the explicitly planned names. Must not recalculate.
    fn delete_planned(&self, repo: &str, planned: &[String]) -> DeleteReport;
}

/// Local workspace port for sync.
pub trait SyncWorkspacePort: Send + Sync {
    fn load_labels(&self, path: &std::path::Path) -> Result<Vec<Label>, Error>;
    fn current_target_repo(&self) -> Option<String>;
}

#[derive(Debug, Clone)]
pub struct PrepareSyncInput {
    pub labels_path: PathBuf,
    pub all: bool,
    pub delete_unmanaged: bool,
    pub dry_run: bool,
    pub yes: bool,
    pub force: bool,
    pub keep: Vec<String>,
    pub verbose: bool,
}

#[derive(Debug, Clone)]
pub struct SyncPlan {
    pub repo: String,
    pub load_local: bool,
    pub core: Vec<Label>,
    pub local: LocalConfig,
    pub managed: Vec<Label>,
    pub selected: Vec<Label>,
    pub remote: Vec<String>,
    pub mismatches: Vec<labels::CaseMismatch>,
    pub deletions: DeleteReport,
    pub threshold_exceeded: bool,
    pub threshold_limit: usize,
    pub dry_run: bool,
    pub delete_unmanaged: bool,
    pub yes: bool,
    pub force: bool,
    pub verbose: bool,
    pub keep: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncOutput {
    pub command: &'static str,
    pub repository: String,
    pub dry_run: bool,
    pub synced: usize,
    pub created: usize,
    pub updated: usize,
    pub deleted: usize,
    pub failed: usize,
    pub cancelled: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncSimulation {
    pub command: &'static str,
    pub repository: String,
    pub dry_run: bool,
    pub selected: usize,
    pub create: usize,
    pub update: usize,
    pub delete: usize,
    pub failed: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

pub fn resolve_target(
    named: Option<String>,
    choice: Option<SyncTarget>,
    current: Option<String>,
) -> TargetDecision {
    let Some(named) = named else {
        return match current {
            Some(repo) => TargetDecision::Use(TargetRepo {
                repo,
                load_local: true,
            }),
            None => TargetDecision::Ask {
                named: String::new(),
                current: String::new(),
            }, // will be treated as NoTargetRepo by caller
        };
    };

    let Some(current) = current else {
        return match choice {
            Some(SyncTarget::Current) => TargetDecision::Ask {
                named,
                current: String::new(),
            },
            _ => TargetDecision::Use(TargetRepo {
                repo: named,
                load_local: false,
            }),
        };
    };

    if named.eq_ignore_ascii_case(&current) {
        return TargetDecision::Use(match choice {
            Some(SyncTarget::Named) => TargetRepo {
                repo: named,
                load_local: false,
            },
            _ => TargetRepo {
                repo: current,
                load_local: true,
            },
        });
    }

    match choice {
        Some(SyncTarget::Current) => TargetDecision::Use(TargetRepo {
            repo: current,
            load_local: true,
        }),
        Some(SyncTarget::Named) => TargetDecision::Use(TargetRepo {
            repo: named,
            load_local: false,
        }),
        None => TargetDecision::Ask { named, current },
    }
}

pub fn prepare(
    workspace: &dyn SyncWorkspacePort,
    remote: &dyn SyncRemotePort,
    input: PrepareSyncInput,
    resolved_target: TargetRepo,
) -> Result<SyncPlan, Error> {
    let labels_parsed = workspace.load_labels(&input.labels_path)?;

    if labels_parsed.is_empty() {
        return Err(Error::LabelManifest {
            reason: format!("{} contains no labels", input.labels_path.display()),
        });
    }

    let local = labels::LocalConfig::default();
    let managed = labels_parsed.clone();
    let selected: Vec<Label> = labels_parsed
        .iter()
        .filter(|label| input.all || label.is_ailura())
        .cloned()
        .collect();

    if selected.is_empty() {
        return Err(Error::LabelManifest {
            reason: format!(
                "no labels marked with `{}` were found in {}",
                labels::AILURA_MARKER,
                input.labels_path.display()
            ),
        });
    }

    let remote_labels = remote.list(&resolved_target.repo)?;
    let mismatches = labels::case_mismatches(&remote_labels, &managed);
    let deletions = labels::deletion_plan(&remote_labels, &managed, &input.keep);
    let threshold_exceeded = input.delete_unmanaged
        && labels::deletion_threshold_exceeded(deletions.planned.len(), remote_labels.len());
    let threshold_limit = labels::deletion_limit(remote_labels.len());

    let mut warnings = Vec::new();
    if threshold_exceeded {
        warnings.push(format!(
            "deletion threshold would block real deletion without --force: {} planned deletion(s) exceed the limit of {} for {} remote label(s)",
            deletions.planned.len(),
            threshold_limit,
            remote_labels.len()
        ));
    }

    Ok(SyncPlan {
        repo: resolved_target.repo,
        load_local: resolved_target.load_local,
        core: labels_parsed,
        local,
        managed,
        selected,
        remote: remote_labels,
        mismatches,
        deletions,
        threshold_exceeded,
        threshold_limit,
        dry_run: input.dry_run,
        delete_unmanaged: input.delete_unmanaged,
        yes: input.yes,
        force: input.force,
        verbose: input.verbose,
        keep: input.keep,
        warnings,
    })
}

fn count_actions(report: &SyncReport, action: SyncAction) -> usize {
    report
        .synced
        .iter()
        .filter(|label| label.action == action)
        .count()
}

pub struct SyncCounts {
    pub selected: usize,
    pub create: usize,
    pub update: usize,
    pub delete: usize,
}

pub fn simulate(plan: &SyncPlan) -> SyncCounts {
    let creates = plan
        .selected
        .iter()
        .filter(|label| {
            !plan
                .remote
                .iter()
                .any(|name| labels::same_name(name, &label.name))
        })
        .count();
    let updates = plan.selected.len() - creates;
    let delete_count = if plan.delete_unmanaged {
        plan.deletions.planned.len()
    } else {
        0
    };
    SyncCounts {
        selected: plan.selected.len(),
        create: creates,
        update: updates,
        delete: delete_count,
    }
}

pub enum SyncEvent<'a> {
    Synced(&'a SyncReport),
    Deleted(&'a DeleteReport),
    DeletionSkipped,
}

pub struct SyncResult {
    pub synced: usize,
    pub created: usize,
    pub updated: usize,
    pub deleted: usize,
    pub failed: usize,
}

/// Apply the authorized changes in order. A systemic failure never proceeds to
/// delete, and deletion uses exactly the names captured in the authorized plan.
pub fn apply(
    remote: &dyn SyncRemotePort,
    plan: &SyncPlan,
    mut observe: impl FnMut(SyncEvent<'_>) -> Result<(), Error>,
) -> Result<SyncResult, Error> {
    let synced = remote.sync(&plan.repo, &plan.selected, &plan.remote);
    observe(SyncEvent::Synced(&synced))?;
    let deleted = if plan.delete_unmanaged
        && !plan.deletions.planned.is_empty()
        && !synced.systemic_failure()
    {
        let report = remote.delete_planned(&plan.repo, &plan.deletions.planned);
        observe(SyncEvent::Deleted(&report))?;
        report
    } else {
        if plan.delete_unmanaged && synced.systemic_failure() {
            observe(SyncEvent::DeletionSkipped)?;
        }
        DeleteReport::default()
    };
    Ok(SyncResult {
        synced: synced.synced.len(),
        created: count_actions(&synced, SyncAction::Created),
        updated: count_actions(&synced, SyncAction::Updated),
        deleted: deleted.deleted.len(),
        failed: synced.failed.len() + deleted.failed.len(),
    })
}
