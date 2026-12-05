use std::path::{Path, PathBuf};

use crate::domain::adoption::AdoptionManifest as Adoption;
use crate::domain::adoption::{AdoptionInput, AdoptionManifest};
use crate::domain::manifest::{self, Channel, Manifest};
use crate::domain::overrides::LocalConfig;
use crate::domain::source::SourceSelector;

use crate::Error;
use crate::application::materialization as materialize;
use crate::application::ports::SnapshotLocation as Snapshot;
use crate::domain::source::Source;

/// Port: load existing workspace state and persist plan results (no prompting, no CLI).
pub trait WorkspacePort {
    fn read_existing_label_bytes(&self, _root: &Path) -> Option<Vec<u8>> {
        None
    }
    fn label_codec(&self) -> &dyn super::label_composition::LabelCodec;
    fn render_manifest(&self, draft: &ManifestDraft) -> Result<String, Error>;
    fn load_existing(&self, root: &Path) -> Result<ExistingState, Error>;
    fn load_snapshot_content(
        &self,
        snapshot: &Snapshot,
        handoff: HandoffSelection,
    ) -> Result<SnapshotContent, Error>;
    fn validate_render(&self, snapshot: &Snapshot, adoption: &Adoption) -> Result<(), Error>;
    fn render_templates(
        &self,
        snapshot: &Snapshot,
        adoption: &Adoption,
    ) -> Result<Vec<crate::application::materialization::Rendered>, Error>;
    fn write_file(&self, path: &Path, bytes: &[u8]) -> Result<(), Error>;
    fn migrate_overrides(&self, root: &Path) -> Result<(), Error>;
    fn save_legacy_adoption(&self, root: &Path, adoption: &Adoption) -> Result<(), Error>;
    fn plan_materialization(
        &self,
        snapshot: &Snapshot,
        rendered: Vec<crate::application::materialization::Rendered>,
        target: &Path,
    ) -> Result<materialize::Plan, Error>;
    fn apply_materialization(
        &self,
        plan: materialize::Plan,
        overwrite: bool,
        dry_run: bool,
    ) -> Result<materialize::Report, Error>;
}

/// Port: resolve a standard source (cache policy decided by implementation from dry_run).
pub trait SourcePort {
    fn resolve(
        &self,
        repo: &str,
        source: &Source,
        dry_run: bool,
    ) -> Result<(Snapshot, String, String), Error>;
}

/// Fully resolved input for prepare. No prompts, no streams, no Clap.
/// Note: legacy command Mode (init/update) does not change domain behavior; both
/// commands share the same prepare/apply path and persistence rules. Decision
/// persistence remains manifest/legacy-config compatible as before (no silent change).
#[derive(Debug, Clone)]
pub struct PrepareInput {
    pub path: PathBuf,
    pub repo: String,
    pub source: Source,
    /// Explicit ref selector for manifest/source metadata.
    pub selector: SourceSelector,
    pub decisions: AdoptionInput,
    pub dry_run: bool,
    pub force: bool,
    /// Handoff selected before application.
    pub handoff: HandoffSelection,
    /// When true, version question was not asked because branch/rev was explicit.
    pub version_explicit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoffSelection {
    Console,
    Clipboard,
    None,
}

/// Immutable plan. Preparing does not mutate target state.
pub struct AdoptionPlan {
    pub path: PathBuf,
    pub dry_run: bool,
    pub force: bool,
    pub handoff: HandoffSelection,
    pub source: ResolvedSourceMeta,
    pub adoption: AdoptionManifest,
    pub file_plan: materialize::Plan,
    pub manifest_doc: Option<String>,
    pub manifest_path: PathBuf,
    pub write_manifest: bool,
    pub migrate_overrides: bool,
    pub legacy_config_exists: bool,
    pub warnings: Vec<String>,
    /// Handoff prompt text if available in snapshot.
    pub handoff_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSourceMeta {
    pub repo: String,
    pub reference: String,
    pub commit: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AdoptionReport {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub applied: bool,
    pub changed: bool,
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ApplyOutcome {
    pub report: AdoptionReport,
    pub handoff_message: Option<String>,
}

pub struct ExistingState {
    pub legacy_adoption: Adoption,
    pub legacy_repo: Option<String>,
    pub legacy_existed: bool,
    pub loaded_manifest: Option<ManifestState>,
    pub loaded_overrides: LocalConfig,
    pub existing_labels: Option<String>,
    pub migrate_legacy_overrides: bool,
}

/// Snapshot content needed by prepare, loaded through workspace port.
pub struct SnapshotContent {
    pub labels_yaml_core: Vec<crate::application::labels::Label>,
    pub handoff_text: Option<String>,
}

pub fn load_existing(workspace: &dyn WorkspacePort, root: &Path) -> Result<ExistingState, Error> {
    workspace.load_existing(root)
}

pub fn resolve_source(
    source_port: &dyn SourcePort,
    repo: &str,
    source: &Source,
    dry_run: bool,
) -> Result<(Snapshot, String, String), Error> {
    source_port.resolve(repo, source, dry_run)
}

/// Resolves source selection from scope + existing state.
pub fn resolve_source_kind(
    branch: bool,
    rev: Option<&str>,
    adoption: &Adoption,
    loaded_manifest: Option<&ManifestState>,
) -> (Source, SourceSelector, Option<String>) {
    let pinned = pinned_version(branch, rev, adoption, loaded_manifest);
    let selector = if branch {
        SourceSelector::Branch
    } else if let Some(rev) = rev {
        SourceSelector::Rev(rev.to_owned())
    } else if let Some(lm) = loaded_manifest {
        if lm.manifest.is_rolling() {
            SourceSelector::Branch
        } else if let Some(v) = &lm.manifest.source.version {
            SourceSelector::Rev(v.clone())
        } else if let Some(v) = &pinned {
            SourceSelector::Rev(v.clone())
        } else {
            SourceSelector::LatestRelease
        }
    } else if let Some(v) = &pinned {
        SourceSelector::Rev(v.clone())
    } else {
        SourceSelector::LatestRelease
    };
    let kind = match &selector {
        SourceSelector::Branch => Source::Branch,
        SourceSelector::Rev(v) => Source::Rev(v.clone()),
        SourceSelector::LatestRelease => Source::LatestRelease,
    };
    (kind, selector, pinned)
}

fn pinned_version(
    branch: bool,
    rev: Option<&str>,
    adoption: &Adoption,
    loaded: Option<&ManifestState>,
) -> Option<String> {
    if branch {
        return None;
    }
    if let Some(rev) = rev {
        return Some(rev.to_owned());
    }
    if let Some(lm) = loaded {
        if let Some(v) = &lm.manifest.source.version {
            return Some(v.clone());
        }
        if lm.manifest.is_rolling() {
            return None;
        }
    }
    adoption.pinned_version().map(str::to_string)
}

/// Prepares a complete immutable plan. No mutation.
pub fn prepare(
    workspace: &dyn WorkspacePort,
    input: PrepareInput,
    existing: &ExistingState,
    snapshot: &Snapshot,
    snapshot_content: &SnapshotContent,
    resolved_reference: String,
    resolved_commit: String,
) -> Result<AdoptionPlan, Error> {
    let repo = input.repo.clone();

    let mut adoption = resolve_adoption(existing, &repo);

    adoption.version = resolved_reference.clone();
    adoption.repo = repo.clone();
    // Apply resolved decisions (flags/prompts already resolved by command layer).
    adoption.apply(input.decisions.clone());

    workspace.validate_render(snapshot, &adoption)?;

    let (labels_yaml, label_issues) =
        compose_labels(workspace.label_codec(), existing, snapshot_content)?;

    let rendered = workspace.render_templates(snapshot, &adoption)?;
    let mut file_plan = workspace.plan_materialization(snapshot, rendered, &input.path)?;
    file_plan.inject(
        ".github/labels.yml".to_owned(),
        labels_yaml.into_bytes(),
        workspace.read_existing_label_bytes(&input.path).as_deref(),
    );

    let manifest_path = input.path.join(manifest::PATH);
    let manifest_doc = Some(workspace.render_manifest(&plan_manifest(
        &adoption,
        &resolved_reference,
        existing.loaded_manifest.as_ref(),
    ))?);
    let write_manifest = true;

    let migrate_overrides = existing.migrate_legacy_overrides;

    let mut warnings = Vec::new();
    warnings.extend(label_issues);
    if input.handoff != HandoffSelection::None && snapshot_content.handoff_text.is_some() {
        warnings.push(
            "agent-handoff: review and complete remaining implementation instructions".to_string(),
        );
    }

    let handoff_text = snapshot_content.handoff_text.clone();

    let adoption_manifest = adoption.clone();

    Ok(AdoptionPlan {
        path: input.path.clone(),
        dry_run: input.dry_run,
        force: input.force,
        handoff: input.handoff,
        source: ResolvedSourceMeta {
            repo,
            reference: resolved_reference,
            commit: resolved_commit,
        },
        adoption: adoption_manifest,
        file_plan,
        manifest_doc,
        manifest_path,
        write_manifest,
        migrate_overrides,
        legacy_config_exists: existing.legacy_existed,
        warnings,
        handoff_text,
    })
}

/// Applies a prepared plan through workspace port. No re-read of source; no prompt.
#[allow(clippy::result_large_err)]
pub fn apply(
    workspace: &dyn WorkspacePort,
    plan: AdoptionPlan,
    command: &'static str,
) -> Result<ApplyOutcome, (Error, AdoptionReport)> {
    let mut report = AdoptionReport {
        command,
        path: plan.path.display().to_string(),
        dry_run: plan.dry_run,
        applied: false,
        changed: false,
        created: 0,
        updated: 0,
        unchanged: 0,
        conflicts: Vec::new(),
        warnings: plan.warnings.clone(),
    };

    // Materialize files through workspace port.
    let materialized =
        match workspace.apply_materialization(plan.file_plan, plan.force, plan.dry_run) {
            Ok(r) => r,
            Err(e) => {
                report.conflicts = vec!["materialization failed".to_string()];
                return Err((e, report));
            }
        };

    report.created = materialized.created;
    report.updated = materialized.updated;
    report.unchanged = materialized.unchanged;
    report.conflicts = materialized.conflicts.clone();
    report.changed = materialized.created + materialized.updated > 0;

    // Determine if we should persist manifest/overrides/config.
    if !plan.dry_run && materialized.is_clean() {
        if plan.write_manifest {
            if let Some(doc) = plan.manifest_doc {
                if let Err(e) = workspace.write_file(&plan.manifest_path, doc.as_bytes()) {
                    return Err((e, report));
                }
            }
        }
        if plan.migrate_overrides {
            if let Err(e) = workspace.migrate_overrides(&plan.path) {
                return Err((e, report));
            }
        }
        if plan.legacy_config_exists {
            let adoption = plan.adoption.clone();
            if let Err(e) = workspace.save_legacy_adoption(&plan.path, &adoption) {
                return Err((e, report));
            }
        }
        report.applied = true;
    }

    // Handoff message prepared (emission is command/presentation concern).
    let handoff_message = match plan.handoff {
        HandoffSelection::None => None,
        HandoffSelection::Console | HandoffSelection::Clipboard => plan.handoff_text.clone(),
    };

    Ok(ApplyOutcome {
        report,
        handoff_message,
    })
}

pub fn resolve_adoption(existing: &ExistingState, repo: &str) -> Adoption {
    if let Some(state) = &existing.loaded_manifest {
        adoption_from_manifest(&state.manifest, repo, &existing.legacy_adoption)
    } else {
        let mut adoption = existing.legacy_adoption.clone();
        adoption.repo = repo.to_owned();
        adoption
    }
}

fn adoption_from_manifest(manifest: &Manifest, repo: &str, legacy: &Adoption) -> Adoption {
    let mut a = legacy.clone();
    a.repo = repo.to_string();
    if let Some(v) = &manifest.source.version {
        a.version = v.clone();
    }
    a.release = match manifest.release.mode {
        manifest::ReleaseMode::Disabled => "none".to_string(),
        manifest::ReleaseMode::Grouped | manifest::ReleaseMode::Independent => {
            "release-please".to_string()
        }
    };
    a.deploy = manifest.deploy.enabled;
    a
}

fn compose_labels(
    codec: &dyn super::label_composition::LabelCodec,
    existing: &ExistingState,
    snapshot_content: &SnapshotContent,
) -> Result<(String, Vec<String>), Error> {
    let composed = crate::application::label_composition::compose(
        codec,
        &snapshot_content.labels_yaml_core,
        existing.loaded_overrides.clone(),
        existing.existing_labels.as_deref(),
    )?;
    Ok((composed.yaml, composed.collisions))
}

pub struct ManifestState {
    pub manifest: Manifest,
    pub original: String,
}

pub enum ManifestDraft {
    Update {
        original: String,
        channel: Channel,
        version: Option<String>,
    },
    Create(Manifest),
}

fn plan_manifest(
    adoption: &Adoption,
    reference: &str,
    existing: Option<&ManifestState>,
) -> ManifestDraft {
    let rolling = reference == "HEAD";
    let channel = if rolling {
        Channel::Rolling
    } else {
        Channel::Release
    };
    let version = (!rolling).then(|| reference.trim().trim_start_matches('v').to_string());
    if let Some(existing) = existing {
        return ManifestDraft::Update {
            original: existing.original.clone(),
            channel,
            version,
        };
    }
    ManifestDraft::Create(Manifest {
        schema_version: manifest::SCHEMA_VERSION,
        modules: vec!["github-policy".to_string()],
        source: manifest::Source { channel, version },
        project: manifest::Project {
            project_type: "single".to_string(),
        },
        module_options: Vec::new(),
        release: manifest::Release {
            mode: if adoption.uses_release_please() {
                manifest::ReleaseMode::Grouped
            } else {
                manifest::ReleaseMode::Disabled
            },
        },
        publish: manifest::Capability { enabled: false },
        deploy: manifest::Capability {
            enabled: adoption.deploy,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::migration::legacy_config::Config;
    use crate::infrastructure::workspace::filesystem;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn self_legacy_migration(root: &Path) -> bool {
        !root
            .join(crate::infrastructure::documents::overrides::PATH)
            .exists()
            && root
                .join(crate::infrastructure::documents::overrides::LEGACY_PATH)
                .is_file()
    }

    struct FakeWorkspace {
        existing: ExistingState,
        content: SnapshotContent,
        writes: Rc<RefCell<usize>>,
        legacy_saves: Rc<RefCell<usize>>,
        migrations: Rc<RefCell<usize>>,
        materialize_calls: Rc<RefCell<Vec<(bool, bool)>>>,
    }

    impl FakeWorkspace {
        fn new(root: &Path) -> Self {
            Self {
                existing: ExistingState {
                    legacy_adoption: crate::domain::adoption::AdoptionManifest::from_config(
                        &Config::load(root).expect("config"),
                        "",
                    ),
                    legacy_repo: None,
                    legacy_existed: false,
                    loaded_manifest: None,
                    loaded_overrides: crate::infrastructure::documents::overrides::load(root)
                        .expect("overrides")
                        .config,
                    existing_labels: None,
                    migrate_legacy_overrides: self_legacy_migration(root),
                },
                content: SnapshotContent {
                    labels_yaml_core: vec![],
                    handoff_text: None,
                },
                writes: Rc::new(RefCell::new(0)),
                legacy_saves: Rc::new(RefCell::new(0)),
                migrations: Rc::new(RefCell::new(0)),
                materialize_calls: Rc::new(RefCell::new(vec![])),
            }
        }
    }

    impl WorkspacePort for FakeWorkspace {
        fn label_codec(&self) -> &dyn crate::application::label_composition::LabelCodec {
            &crate::infrastructure::documents::labels::YamlLabels
        }

        fn render_manifest(
            &self,
            draft: &crate::application::adoption::ManifestDraft,
        ) -> Result<String, crate::Error> {
            crate::infrastructure::documents::manifest::render_draft(draft)
        }

        fn read_existing_label_bytes(&self, root: &std::path::Path) -> Option<Vec<u8>> {
            std::fs::read(root.join(".github/labels.yml")).ok()
        }

        fn load_existing(&self, root: &Path) -> Result<ExistingState, Error> {
            // reload fresh config (not Clone)
            Ok(ExistingState {
                legacy_adoption: crate::domain::adoption::AdoptionManifest::from_config(
                    &Config::load(root)?,
                    "",
                ),
                legacy_repo: None,
                legacy_existed: self.existing.legacy_existed,
                loaded_manifest: None,
                loaded_overrides: crate::infrastructure::documents::overrides::load(root)?.config,
                existing_labels: self.existing.existing_labels.clone(),
                migrate_legacy_overrides: self_legacy_migration(root),
            })
        }
        fn load_snapshot_content(
            &self,
            _snapshot: &Snapshot,
            _handoff: HandoffSelection,
        ) -> Result<SnapshotContent, Error> {
            Ok(SnapshotContent {
                labels_yaml_core: self.content.labels_yaml_core.clone(),
                handoff_text: self.content.handoff_text.clone(),
            })
        }
        fn validate_render(&self, _snapshot: &Snapshot, _adoption: &Adoption) -> Result<(), Error> {
            Ok(())
        }
        fn render_templates(
            &self,
            _snapshot: &Snapshot,
            _adoption: &Adoption,
        ) -> Result<Vec<crate::application::materialization::Rendered>, Error> {
            Ok(vec![])
        }
        fn write_file(&self, _path: &Path, _bytes: &[u8]) -> Result<(), Error> {
            *self.writes.borrow_mut() += 1;
            Ok(())
        }
        fn migrate_overrides(&self, _root: &Path) -> Result<(), Error> {
            *self.migrations.borrow_mut() += 1;
            Ok(())
        }
        fn save_legacy_adoption(&self, _root: &Path, _adoption: &Adoption) -> Result<(), Error> {
            *self.legacy_saves.borrow_mut() += 1;
            Ok(())
        }
        fn plan_materialization(
            &self,
            snapshot: &Snapshot,
            _rendered: Vec<crate::application::materialization::Rendered>,
            target: &Path,
        ) -> Result<materialize::Plan, Error> {
            filesystem::plan(snapshot, vec![], target)
        }
        fn apply_materialization(
            &self,
            plan: materialize::Plan,
            overwrite: bool,
            dry_run: bool,
        ) -> Result<materialize::Report, Error> {
            self.materialize_calls
                .borrow_mut()
                .push((overwrite, dry_run));
            let mut sink: Vec<u8> = Vec::new();
            filesystem::apply(plan, overwrite, dry_run, &mut sink)
        }
    }

    fn base_input(root: &Path, dry_run: bool) -> PrepareInput {
        PrepareInput {
            path: root.to_path_buf(),
            repo: "acme/standards".to_string(),
            source: Source::Rev("v1.0.0".to_string()),
            selector: SourceSelector::Rev("v1.0.0".to_string()),
            decisions: AdoptionInput {
                codeowners: crate::domain::adoption::Decision::Absent,
                policy: crate::domain::adoption::Decision::Absent,
                status_comment: crate::domain::adoption::Decision::Absent,
                comment_author: crate::domain::adoption::Decision::Absent,
                comment_token: crate::domain::adoption::Decision::Absent,
                release: crate::domain::adoption::Decision::Absent,
                deploy: crate::domain::adoption::Decision::Absent,
                conventions: crate::domain::adoption::Decision::Absent,
            },
            dry_run,
            force: false,
            handoff: HandoffSelection::None,
            version_explicit: true,
        }
    }

    #[test]
    fn dry_run_plans_but_does_not_persist() {
        let temp = crate::test_support::TempDir::new();
        let ws = FakeWorkspace::new(temp.path());
        let existing = ws.load_existing(temp.path()).expect("existing");
        let snapshot = Snapshot::new(
            "acme/standards@v1.0.0".to_string(),
            temp.path().to_path_buf(),
        );
        let content = ws
            .load_snapshot_content(&snapshot, HandoffSelection::None)
            .expect("content");
        let plan = prepare(
            &ws,
            base_input(temp.path(), true),
            &existing,
            &snapshot,
            &content,
            "v1.0.0".into(),
            "abc".into(),
        )
        .expect("prepare");
        let outcome = apply(&ws, plan, "init").expect("apply");
        assert!(!outcome.report.applied);
        assert!(outcome.report.dry_run);
        assert_eq!(*ws.writes.borrow(), 0);
        assert_eq!(*ws.legacy_saves.borrow(), 0);
        assert_eq!(*ws.migrations.borrow(), 0);
        assert_eq!(ws.materialize_calls.borrow().as_slice(), &[(false, true)]);
    }

    #[test]
    fn explicit_false_overrides_config_true() {
        let temp = crate::test_support::TempDir::new();
        let ws = FakeWorkspace::new(temp.path());
        let existing = ws.load_existing(temp.path()).expect("existing");
        let snapshot = Snapshot::new(
            "acme/standards@v1.0.0".to_string(),
            temp.path().to_path_buf(),
        );
        let content = ws
            .load_snapshot_content(&snapshot, HandoffSelection::None)
            .expect("content");
        let mut input = base_input(temp.path(), true);
        input.decisions.policy = crate::domain::adoption::Decision::Set(false);
        let plan = prepare(
            &ws,
            input,
            &existing,
            &snapshot,
            &content,
            "v1.0.0".into(),
            "abc".into(),
        )
        .expect("prepare");
        assert!(!plan.adoption.policy);
    }

    #[test]
    fn equivalent_decisions_produce_equal_plan() {
        let temp = crate::test_support::TempDir::new();
        let ws = FakeWorkspace::new(temp.path());
        let existing = ws.load_existing(temp.path()).expect("existing");
        let snapshot = Snapshot::new(
            "acme/standards@v1.0.0".to_string(),
            temp.path().to_path_buf(),
        );
        let content = ws
            .load_snapshot_content(&snapshot, HandoffSelection::None)
            .expect("content");

        let mut flags = base_input(temp.path(), true);
        flags.decisions.deploy = crate::domain::adoption::Decision::Set(true);
        flags.decisions.release = crate::domain::adoption::Decision::Set("none".into());
        flags.decisions.policy = crate::domain::adoption::Decision::Set(false);

        let mut prompts = base_input(temp.path(), true);
        prompts.decisions.deploy = crate::domain::adoption::Decision::Set(true);
        prompts.decisions.release = crate::domain::adoption::Decision::Set("none".into());
        prompts.decisions.policy = crate::domain::adoption::Decision::Set(false);

        let a = prepare(
            &ws,
            flags,
            &existing,
            &snapshot,
            &content,
            "v1.0.0".into(),
            "abc".into(),
        )
        .expect("prepare");
        let b = prepare(
            &ws,
            prompts,
            &existing,
            &snapshot,
            &content,
            "v1.0.0".into(),
            "abc".into(),
        )
        .expect("prepare");
        assert_eq!(a.adoption, b.adoption);
        assert_eq!(a.source, b.source);
        assert_eq!(a.manifest_doc, b.manifest_doc);
        assert_eq!(a.warnings, b.warnings);
        assert_eq!(a.file_plan.conflicts(), b.file_plan.conflicts());
        assert_eq!(a.file_plan.counts(), b.file_plan.counts());
    }

    #[test]
    fn handoff_text_carried_in_plan_when_selected() {
        let temp = crate::test_support::TempDir::new();
        let mut ws = FakeWorkspace::new(temp.path());
        ws.content.handoff_text = Some("do the thing".to_string());
        let existing = ws.load_existing(temp.path()).expect("existing");
        let snapshot = Snapshot::new(
            "acme/standards@v1.0.0".to_string(),
            temp.path().to_path_buf(),
        );
        let content = ws
            .load_snapshot_content(&snapshot, HandoffSelection::Console)
            .expect("content");
        let mut input = base_input(temp.path(), true);
        input.handoff = HandoffSelection::Console;
        let plan = prepare(
            &ws,
            input,
            &existing,
            &snapshot,
            &content,
            "v1.0.0".into(),
            "abc".into(),
        )
        .expect("prepare");
        assert_eq!(plan.handoff_text.as_deref(), Some("do the thing"));
        assert_eq!(plan.handoff, HandoffSelection::Console);
    }

    #[test]
    fn integrated_fixture_branch_rev_manifest_overrides_real() {
        let temp = crate::test_support::TempDir::new();
        // real manifest on disk
        let manifest = crate::infrastructure::documents::manifest::Manifest {
            schema_version: crate::infrastructure::documents::manifest::SCHEMA_VERSION,
            modules: vec!["github-policy".to_string()],
            source: crate::infrastructure::documents::manifest::Source {
                channel: crate::infrastructure::documents::manifest::Channel::Rolling,
                version: None,
            },
            project: crate::infrastructure::documents::manifest::Project {
                project_type: "single".into(),
            },
            module_options: vec![],
            release: crate::infrastructure::documents::manifest::Release {
                mode: crate::infrastructure::documents::manifest::ReleaseMode::Grouped,
            },
            publish: crate::infrastructure::documents::manifest::Capability { enabled: false },
            deploy: crate::infrastructure::documents::manifest::Capability { enabled: true },
        };
        crate::infrastructure::documents::manifest::Manifest::save_new(temp.path(), &manifest)
            .expect("save manifest");
        // real overrides on disk
        std::fs::create_dir_all(temp.path().join(".ailura")).unwrap();
        std::fs::write(
            temp.path().join(".ailura/overrides.toml"),
            "[[labels.drop]]\nname = \"old\"\n",
        )
        .ok();
        let loaded_manifest: ManifestState =
            crate::infrastructure::documents::manifest::Manifest::load(temp.path())
                .expect("load")
                .expect("present")
                .into();
        let loaded_overrides =
            crate::infrastructure::documents::overrides::load(temp.path()).expect("overrides");
        // overrides parsed (real file); content shape depends on parser, but load must succeed
        let _ = loaded_overrides.config;

        let adoption = crate::domain::adoption::AdoptionManifest::from_config(
            &crate::infrastructure::migration::legacy_config::Config::load(temp.path()).unwrap(),
            "acme/std",
        );
        // branch selected
        let scope_branch = crate::commands::inputs::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: None,
            branch: true,
        };
        let (kind_b, _, _) = resolve_source_kind(
            scope_branch.branch,
            scope_branch.rev.as_deref(),
            &adoption,
            Some(&loaded_manifest),
        );
        assert!(matches!(kind_b, crate::domain::source::Source::Branch));
        // rev selected
        let scope_rev = crate::commands::inputs::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: Some("v3.0.0".into()),
            branch: false,
        };
        let (kind_r, _, _) = resolve_source_kind(
            scope_rev.branch,
            scope_rev.rev.as_deref(),
            &adoption,
            Some(&loaded_manifest),
        );
        assert!(matches!(kind_r, crate::domain::source::Source::Rev(ref v) if v=="v3.0.0"));
        // manifest rolling with no rev/branch falls back to Branch selector
        let scope_default = crate::commands::inputs::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: None,
            branch: false,
        };
        let (_kind_d, sel_d, _) = resolve_source_kind(
            scope_default.branch,
            scope_default.rev.as_deref(),
            &adoption,
            Some(&loaded_manifest),
        );
        assert!(matches!(
            sel_d,
            crate::domain::source::SourceSelector::Branch
        ));
    }

    #[test]
    fn resolve_source_kind_branch_and_rev() {
        let scope_branch = crate::commands::inputs::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: None,
            branch: true,
        };
        let scope_rev = crate::commands::inputs::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: Some("v2.0.0".into()),
            branch: false,
        };
        let temp = crate::test_support::TempDir::new();
        let adoption = crate::domain::adoption::AdoptionManifest::from_config(
            &crate::infrastructure::migration::legacy_config::Config::load(temp.path()).unwrap(),
            "acme/std",
        );
        let (kind_b, sel_b, _) = resolve_source_kind(
            scope_branch.branch,
            scope_branch.rev.as_deref(),
            &adoption,
            None,
        );
        assert!(matches!(kind_b, crate::domain::source::Source::Branch));
        assert!(matches!(
            sel_b,
            crate::domain::source::SourceSelector::Branch
        ));
        let (kind_r, sel_r, _) =
            resolve_source_kind(scope_rev.branch, scope_rev.rev.as_deref(), &adoption, None);
        assert!(matches!(kind_r, crate::domain::source::Source::Rev(ref v) if v=="v2.0.0"));
        assert!(matches!(sel_r, crate::domain::source::SourceSelector::Rev(ref v) if v=="v2.0.0"));
    }

    #[test]
    fn manifest_unknown_keys_preserved_on_update() {
        let temp = crate::test_support::TempDir::new();
        // Create a valid manifest via domain, then inject unknown key.
        let manifest = crate::infrastructure::documents::manifest::Manifest {
            schema_version: crate::infrastructure::documents::manifest::SCHEMA_VERSION,
            modules: vec!["github-policy".to_string()],
            source: crate::infrastructure::documents::manifest::Source {
                channel: crate::infrastructure::documents::manifest::Channel::Release,
                version: Some("0.1.0".into()),
            },
            project: crate::infrastructure::documents::manifest::Project {
                project_type: "single".into(),
            },
            module_options: vec![],
            release: crate::infrastructure::documents::manifest::Release {
                mode: crate::infrastructure::documents::manifest::ReleaseMode::Disabled,
            },
            publish: crate::infrastructure::documents::manifest::Capability { enabled: false },
            deploy: crate::infrastructure::documents::manifest::Capability { enabled: false },
        };
        crate::infrastructure::documents::manifest::Manifest::save_new(temp.path(), &manifest)
            .expect("save");
        // find saved manifest
        let p = temp
            .path()
            .join(crate::infrastructure::documents::manifest::PATH);
        let mut text = std::fs::read_to_string(&p).unwrap();
        text.push_str("\n[custom]\nkeep = \"yes\"\n");
        std::fs::write(&p, text).unwrap();

        let ws = FakeWorkspace::new(temp.path());
        let mut existing = ws.load_existing(temp.path()).expect("existing");
        existing.loaded_manifest = Some(
            crate::infrastructure::documents::manifest::Manifest::load(temp.path())
                .expect("load")
                .expect("manifest")
                .into(),
        );
        let snapshot = Snapshot::new(
            "acme/standards@v1.0.0".to_string(),
            temp.path().to_path_buf(),
        );
        let content = ws
            .load_snapshot_content(&snapshot, HandoffSelection::None)
            .expect("content");
        let plan = prepare(
            &ws,
            base_input(temp.path(), true),
            &existing,
            &snapshot,
            &content,
            "v1.2.0".into(),
            "abc".into(),
        )
        .expect("prepare");
        let doc = plan.manifest_doc.expect("manifest doc");
        assert!(doc.contains("[custom]"));
        assert!(doc.contains("keep = \"yes\""));
    }
}
