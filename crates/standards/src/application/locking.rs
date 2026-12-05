use std::path::{Path, PathBuf};

use ailura_standard::adoption::Adoption;
use ailura_standard::config::Config;
use ailura_standard::labels;
use ailura_standard::lockfile::{self, LockSource, Lockfile};
use ailura_standard::manifest;
use ailura_standard::overrides;
use cli_core::execution::Plan;

use crate::Error;
use crate::application::label_composition;
use crate::application::sources::SourceKind;
use crate::infrastructure::cache::Snapshot;

/// Workspace port for lock preparation/apply. No prompting, no CLI, no output.
pub trait LockWorkspacePort: Send + Sync {
    fn load_manifest(&self, root: &Path) -> Result<Option<manifest::LoadedManifest>, Error>;
    fn load_overrides(&self, root: &Path) -> Result<overrides::LoadedOverrides, Error>;
    fn read_optional_text(&self, path: &Path) -> Result<Option<String>, Error>;
    fn load_legacy_config(&self, root: &Path) -> Result<Config, Error>;
    fn save_lockfile(&self, root: &Path, lock: &Lockfile) -> Result<(), Error>;
}

/// Source resolution port for lock. Dry-run must not mutate remote/cache state.
pub trait LockSourcePort: Send + Sync {
    fn resolve(
        &self,
        repo: &str,
        source: &SourceKind,
        dry_run: bool,
    ) -> Result<(Snapshot, String, String), Error>;
}

#[derive(Debug, Clone)]
pub struct PrepareLockInput {
    pub path: PathBuf,
    pub repo: String,
    pub branch: bool,
    pub rev: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone)]
pub struct LockPlan {
    pub path: PathBuf,
    pub dry_run: bool,
    pub pending: Vec<String>,
    pub lockfile: Lockfile,
}

impl Plan for LockPlan {}

pub fn prepare(
    workspace: &dyn LockWorkspacePort,
    source_port: &dyn LockSourcePort,
    input: PrepareLockInput,
) -> Result<LockPlan, Error> {
    let root = &input.path;
    let Some(loaded) = workspace.load_manifest(root)? else {
        return Err(Error::Config {
            path: root.join(manifest::PATH).display().to_string(),
            reason: "manifest.toml not found; run `standards init` first".to_string(),
        });
    };

    let source = if input.branch {
        SourceKind::Branch
    } else if let Some(rev) = &input.rev {
        SourceKind::Rev(rev.clone())
    } else if loaded.manifest.is_rolling() {
        SourceKind::Branch
    } else if let Some(v) = &loaded.manifest.source.version {
        SourceKind::Rev(v.clone())
    } else {
        SourceKind::LatestRelease
    };
    let (snapshot, resolved_reference, resolved_commit) =
        source_port.resolve(&input.repo, &source, input.dry_run)?;

    let core = labels::load_canonical_labels(snapshot.inner())?;
    let local_overrides = workspace.load_overrides(root)?;
    let existing_labels = workspace.read_optional_text(&root.join(".github/labels.yml"))?;
    let composed =
        label_composition::compose(&core, local_overrides.config, existing_labels.as_deref())?;

    let mut pending: Vec<String> = composed
        .collisions
        .iter()
        .map(|c| format!("label-collision: {c}"))
        .collect();

    let legacy_config = workspace.load_legacy_config(root)?;
    let adoption = Adoption::from_config(&legacy_config, &input.repo);
    for artifact in ailura_standard::catalog::ARTIFACTS {
        if ailura_standard::catalog::installed(artifact, &adoption)
            && !root.join(artifact.path).exists()
        {
            pending.push(format!(
                "{} is missing; run standards init/update",
                artifact.path
            ));
        }
    }

    match existing_labels.as_deref() {
        Some(existing) => {
            if existing != composed.yaml {
                pending.push(
                    ".github/labels.yml differs from composed output; run standards update"
                        .to_string(),
                );
            }
        }
        None => {
            pending.push(".github/labels.yml is missing; run standards init/update".to_string());
        }
    }

    let resolved_version = if loaded.manifest.is_rolling() {
        None
    } else {
        Some(
            resolved_reference
                .trim()
                .trim_start_matches('v')
                .to_string(),
        )
    };

    let mut modules = loaded.manifest.modules.clone();
    modules.sort();
    modules.dedup();

    let lock = Lockfile {
        schema_version: lockfile::SCHEMA_VERSION,
        modules,
        source: LockSource {
            version: resolved_version,
            revision: resolved_commit,
        },
    };

    Ok(LockPlan {
        path: root.clone(),
        dry_run: input.dry_run,
        pending,
        lockfile: lock,
    })
}

pub fn apply(workspace: &dyn LockWorkspacePort, plan: LockPlan) -> Result<LockPlan, Error> {
    if !plan.pending.is_empty() {
        return Err(Error::Config {
            path: plan.path.join(lockfile::PATH).display().to_string(),
            reason: format!(
                "cannot lock: {} pending change(s) require adaptation",
                plan.pending.len()
            ),
        });
    }
    workspace.save_lockfile(&plan.path, &plan.lockfile)?;
    Ok(plan)
}
