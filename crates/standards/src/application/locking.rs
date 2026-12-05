use std::path::{Path, PathBuf};

use crate::domain::adoption::AdoptionManifest as Adoption;
use crate::domain::lockfile::{self, LockSource, Lockfile};
use crate::domain::manifest;
use crate::domain::overrides::LocalConfig;

use crate::Error;
use crate::application::label_composition;
use crate::domain::source::Source;

/// Workspace port for lock preparation/apply. No prompting, no CLI, no output.
pub trait LockWorkspacePort: Send + Sync {
    fn load_manifest(&self, root: &Path) -> Result<Option<manifest::Manifest>, Error>;
    fn label_codec(&self) -> &dyn super::label_composition::LabelCodec;
    fn load_canonical_labels(
        &self,
        snapshot: &super::ports::SnapshotLocation,
    ) -> Result<Vec<crate::domain::overrides::Label>, Error>;
    fn path_exists(&self, path: &Path) -> bool;
    fn load_overrides(&self, root: &Path) -> Result<LocalConfig, Error>;
    fn read_optional_text(&self, path: &Path) -> Result<Option<String>, Error>;
    fn load_legacy_adoption(&self, root: &Path, repo: &str) -> Result<Adoption, Error>;
    fn save_lockfile(&self, root: &Path, lock: &Lockfile) -> Result<(), Error>;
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

pub fn prepare(
    workspace: &dyn LockWorkspacePort,
    source_port: &dyn super::adoption::SourcePort,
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
        Source::Branch
    } else if let Some(rev) = &input.rev {
        Source::Rev(rev.clone())
    } else if loaded.is_rolling() {
        Source::Branch
    } else if let Some(v) = &loaded.source.version {
        Source::Rev(v.clone())
    } else {
        Source::LatestRelease
    };
    let (snapshot, resolved_reference, resolved_commit) =
        source_port.resolve(&input.repo, &source, input.dry_run)?;

    let core = workspace.load_canonical_labels(&snapshot)?;
    let local_overrides = workspace.load_overrides(root)?;
    let existing_labels = workspace.read_optional_text(&root.join(".github/labels.yml"))?;
    let composed = label_composition::compose(
        workspace.label_codec(),
        &core,
        local_overrides,
        existing_labels.as_deref(),
    )?;

    let mut pending: Vec<String> = composed
        .collisions
        .iter()
        .map(|c| format!("label-collision: {c}"))
        .collect();

    let adoption = workspace.load_legacy_adoption(root, &input.repo)?;
    for artifact in crate::domain::catalog::ARTIFACTS {
        if crate::domain::catalog::installed(artifact, &adoption)
            && !workspace.path_exists(&root.join(artifact.path))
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

    let resolved_version = if loaded.is_rolling() {
        None
    } else {
        Some(
            resolved_reference
                .trim()
                .trim_start_matches('v')
                .to_string(),
        )
    };

    let mut modules = loaded.modules.clone();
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
