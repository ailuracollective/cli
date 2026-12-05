use std::path::PathBuf;

use ailura_standard::domain::adoption::AdoptionInput;
use ailura_standard::domain::source::Source;

use crate::Error;

/// #11 owner: adoption (init/update) prepare/apply boundary.
#[derive(Debug, Clone)]
pub struct AdoptionPrepareInput {
    pub repo: String,
    pub source: Source,
    pub path: PathBuf,
    pub options: AdoptionInput,
    pub non_interactive: bool,
}

#[derive(Debug, Clone)]
pub struct AdoptionPlan {
    pub repo: String,
    pub source: Source,
    pub path: PathBuf,
    pub options: AdoptionInput,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AdoptionReport {
    pub path: PathBuf,
    pub dry_run: bool,
    pub changed: bool,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

pub trait AdoptionUseCase {
    fn prepare(&self, input: AdoptionPrepareInput) -> Result<AdoptionPlan, Error>;
    fn apply(&self, plan: AdoptionPlan) -> Result<AdoptionReport, Error>;
}

/// #12 owner: lock prepare/apply boundary.
#[derive(Debug, Clone)]
pub struct LockPrepareInput {
    pub repo: String,
    pub source: Source,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LockPlan {
    pub path: PathBuf,
    pub source: Source,
    pub pending: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct LockReport {
    pub path: PathBuf,
    pub dry_run: bool,
    pub written: bool,
    pub pending: Vec<String>,
}

pub trait LockUseCase {
    fn prepare(&self, input: LockPrepareInput) -> Result<LockPlan, Error>;
    fn apply(&self, plan: LockPlan, dry_run: bool) -> Result<LockReport, Error>;
}

/// #12 owner: sync prepare/apply boundary.
#[derive(Debug, Clone)]
pub struct SyncPrepareInput {
    pub repo: Option<String>,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct SyncPlan {
    pub target_repo: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SyncReport {
    pub target_repo: String,
    pub dry_run: bool,
    pub warnings: Vec<String>,
}

pub trait SyncUseCase {
    fn prepare(&self, input: SyncPrepareInput) -> Result<SyncPlan, Error>;
    fn apply(&self, plan: SyncPlan, dry_run: bool) -> Result<SyncReport, Error>;
}
