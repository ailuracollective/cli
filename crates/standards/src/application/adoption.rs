use std::path::PathBuf;

use crate::Error;
use crate::standard::adoption::Adoption;
use crate::version::source::Source;

/// Input for preparing an adoption (init/update).
#[derive(Debug, Clone)]
pub struct AdoptionPrepareInput {
    pub repo: String,
    pub source: Source,
    pub path: PathBuf,
    pub options: Adoption,
    pub non_interactive: bool,
}

/// Read-only adoption plan. Preparing must not mutate the target.
#[derive(Debug, Clone)]
pub struct AdoptionPlan {
    pub repo: String,
    pub source: Source,
    pub path: PathBuf,
    pub options: Adoption,
    pub changes: Vec<String>,
    pub warnings: Vec<String>,
}

/// Result of applying an adoption plan.
#[derive(Debug, Clone)]
pub struct AdoptionReport {
    pub path: PathBuf,
    pub dry_run: bool,
    pub changed: bool,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

/// Adoption use case boundary (init/update). #11 owns implementation and registration.
pub trait AdoptionUseCase {
    fn prepare(&self, input: AdoptionPrepareInput) -> Result<AdoptionPlan, Error>;
    fn apply(&self, plan: AdoptionPlan) -> Result<AdoptionReport, Error>;
}

/// Input for preparing lock finalization.
#[derive(Debug, Clone)]
pub struct LockPrepareInput {
    pub repo: String,
    pub source: Source,
    pub path: PathBuf,
}

/// Read-only lock plan.
#[derive(Debug, Clone)]
pub struct LockPlan {
    pub path: PathBuf,
    pub source: Source,
    pub pending: Vec<String>,
}

/// Result of lock application.
#[derive(Debug, Clone)]
pub struct LockReport {
    pub path: PathBuf,
    pub dry_run: bool,
    pub written: bool,
    pub pending: Vec<String>,
}

/// Lock use case boundary. #12 owns implementation and registration.
pub trait LockUseCase {
    fn prepare(&self, input: LockPrepareInput) -> Result<LockPlan, Error>;
    fn apply(&self, plan: LockPlan, dry_run: bool) -> Result<LockReport, Error>;
}

/// Input for preparing label sync.
#[derive(Debug, Clone)]
pub struct SyncPrepareInput {
    pub repo: Option<String>,
    pub path: PathBuf,
}

/// Read-only sync plan.
#[derive(Debug, Clone)]
pub struct SyncPlan {
    pub target_repo: String,
    pub selected: usize,
    pub warnings: Vec<String>,
}

/// Result of sync application.
#[derive(Debug, Clone)]
pub struct SyncReport {
    pub target_repo: String,
    pub dry_run: bool,
    pub warnings: Vec<String>,
}

/// Sync use case boundary. #12 owns implementation and registration.
pub trait SyncUseCase {
    fn prepare(&self, input: SyncPrepareInput) -> Result<SyncPlan, Error>;
    fn apply(&self, plan: SyncPlan, dry_run: bool) -> Result<SyncReport, Error>;
}
