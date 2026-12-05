use std::path::{Path, PathBuf};

use ailura_standard::adoption::Adoption;
use ailura_standard::config::Config;
use ailura_standard::domain::adoption::{AdoptionInput, AdoptionManifest};
use ailura_standard::domain::source::SourceSelector;
use ailura_standard::labels;
use ailura_standard::manifest::{self, Channel, Manifest};
use ailura_standard::overrides;
use ailura_standard::scope::ScopeArgs;

use crate::Error;
use crate::application::sources::SourceKind;
use crate::infrastructure::cache::Snapshot;
use crate::infrastructure::workspace::filesystem as materialize;

/// Port: load existing workspace state and persist plan results (no prompting, no CLI).
pub trait WorkspacePort {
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
    ) -> Result<Vec<crate::infrastructure::templates::render::Rendered>, Error>;
    fn write_file(&self, path: &Path, bytes: &[u8]) -> Result<(), Error>;
    fn migrate_overrides(&self, root: &Path) -> Result<(), Error>;
    fn save_legacy_adoption(&self, root: &Path, adoption: &Adoption) -> Result<(), Error>;
    fn plan_materialization(
        &self,
        snapshot: &Snapshot,
        rendered: Vec<crate::infrastructure::templates::render::Rendered>,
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
        source: &SourceKind,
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
    pub source: SourceKind,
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

impl cli_core::execution::Plan for AdoptionPlan {
    fn requires_confirmation(&self) -> bool {
        false
    }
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
    pub legacy_config: Config,
    pub legacy_existed: bool,
    pub loaded_manifest: Option<manifest::LoadedManifest>,
    pub loaded_overrides: overrides::LoadedOverrides,
    pub existing_labels: Option<String>,
}

/// Snapshot content needed by prepare, loaded through workspace port.
pub struct SnapshotContent {
    pub labels_yaml_core: Vec<ailura_standard::labels::Label>,
    pub handoff_text: Option<String>,
}

pub fn load_existing(workspace: &dyn WorkspacePort, root: &Path) -> Result<ExistingState, Error> {
    workspace.load_existing(root)
}

pub fn resolve_source(
    source_port: &dyn SourcePort,
    repo: &str,
    source: &SourceKind,
    dry_run: bool,
) -> Result<(Snapshot, String, String), Error> {
    source_port.resolve(repo, source, dry_run)
}

/// Resolves source selection from scope + existing state.
pub fn resolve_source_kind(
    scope: &ScopeArgs,
    adoption: &Adoption,
    loaded_manifest: Option<&manifest::LoadedManifest>,
) -> (SourceKind, SourceSelector, Option<String>) {
    let pinned = pinned_version(scope, adoption, loaded_manifest);
    let selector = if scope.branch {
        SourceSelector::Branch
    } else if let Some(rev) = &scope.rev {
        SourceSelector::Rev(rev.clone())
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
        SourceSelector::Branch => SourceKind::Branch,
        SourceSelector::Rev(v) => SourceKind::Rev(v.clone()),
        SourceSelector::LatestRelease => SourceKind::LatestRelease,
    };
    (kind, selector, pinned)
}

fn pinned_version(
    scope: &ScopeArgs,
    adoption: &Adoption,
    loaded: Option<&manifest::LoadedManifest>,
) -> Option<String> {
    if scope.branch {
        return None;
    }
    if let Some(rev) = &scope.rev {
        return Some(rev.clone());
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

    let mut adoption = if let Some(ref lm) = existing.loaded_manifest {
        adoption_from_manifest(&lm.manifest, &repo, &existing.legacy_config)
    } else {
        Adoption::from_config(&existing.legacy_config, &repo)
    };

    adoption.version = resolved_reference.clone();
    adoption.repo = repo.clone();
    // Apply resolved decisions (flags/prompts already resolved by command layer).
    adoption.apply_input(input.decisions.clone());

    workspace.validate_render(snapshot, &adoption)?;

    let (labels_yaml, label_issues) = compose_labels(existing, snapshot_content)?;

    let rendered = workspace.render_templates(snapshot, &adoption)?;
    let mut file_plan = workspace.plan_materialization(snapshot, rendered, &input.path)?;
    inject_generated_file(&mut file_plan, ".github/labels.yml", labels_yaml.as_bytes());

    let manifest_path = input.path.join(manifest::PATH);
    let (manifest_doc, write_manifest) = plan_manifest(
        &adoption,
        &resolved_reference,
        existing.loaded_manifest.as_ref(),
    )?;

    let migrate_overrides = should_migrate_overrides(&input.path);

    let mut warnings = Vec::new();
    warnings.extend(label_issues);
    if input.handoff != HandoffSelection::None && snapshot.exists("docs/agent-handoff.md") {
        warnings.push(
            "agent-handoff: review and complete remaining implementation instructions".to_string(),
        );
    }

    let handoff_text = snapshot_content.handoff_text.clone();

    let adoption_manifest = adoption.to_domain();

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
            let adoption = Adoption::from_domain(plan.adoption.clone());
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

fn adoption_from_manifest(manifest: &Manifest, repo: &str, legacy: &Config) -> Adoption {
    let mut a = Adoption::from_config(legacy, repo);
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
    existing: &ExistingState,
    snapshot_content: &SnapshotContent,
) -> Result<(String, Vec<String>), Error> {
    let core = snapshot_content.labels_yaml_core.clone();
    let mut local = existing.loaded_overrides.config.clone();

    if let Some(text) = &existing.existing_labels {
        if let Ok(existing_labels) = labels::parse_manifest(text) {
            for label in existing_labels {
                let in_core = core
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(&label.name));
                let in_extensions = local
                    .extensions
                    .iter()
                    .any(|e| e.name.eq_ignore_ascii_case(&label.name));
                let dropped = local
                    .drops
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(&label.name));
                if !in_core && !in_extensions && !dropped {
                    local.extensions.push(label);
                }
            }
        }
    }

    let collisions = labels::detect_collisions(&core, &local);
    let managed = labels::effective_labels(&core, &local)?;
    let yaml = labels::render_yaml(&managed);
    Ok((yaml, collisions))
}

fn inject_generated_file(plan: &mut materialize::Plan, path: &str, bytes: &[u8]) {
    plan.inject(path.to_string(), bytes.to_vec());
}

fn plan_manifest(
    adoption: &Adoption,
    reference: &str,
    existing: Option<&manifest::LoadedManifest>,
) -> Result<(Option<String>, bool), Error> {
    if let Some(existing) = existing {
        let mut doc = existing.document.clone();
        manifest::set_source_channel(
            &mut doc,
            if reference == "HEAD" {
                Channel::Rolling
            } else {
                Channel::Release
            },
        );
        if reference != "HEAD" {
            let v = reference.trim().trim_start_matches('v').to_string();
            manifest::set_source_version(&mut doc, Some(&v));
        } else {
            manifest::set_source_version(&mut doc, None);
        }
        return Ok((Some(doc.to_string()), true));
    }

    let manifest = Manifest {
        schema_version: manifest::SCHEMA_VERSION,
        modules: vec!["github-policy".to_string()],
        source: manifest::Source {
            channel: if reference == "HEAD" {
                Channel::Rolling
            } else {
                Channel::Release
            },
            version: if reference == "HEAD" {
                None
            } else {
                Some(reference.trim().trim_start_matches('v').to_string())
            },
        },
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
    };
    let mut doc = toml_edit::DocumentMut::new();
    doc["schema-version"] = toml_edit::value(manifest.schema_version as i64);
    let mut mods = toml_edit::Array::default();
    for m in &manifest.modules {
        mods.push(m.as_str());
    }
    doc["modules"] = toml_edit::value(mods);
    doc["source"]["channel"] = toml_edit::value(match manifest.source.channel {
        Channel::Release => "release",
        Channel::Rolling => "rolling",
    });
    if let Some(v) = &manifest.source.version {
        doc["source"]["version"] = toml_edit::value(v.as_str());
    }
    doc["project"]["type"] = toml_edit::value(manifest.project.project_type.as_str());
    doc["release"]["mode"] = toml_edit::value(match manifest.release.mode {
        manifest::ReleaseMode::Disabled => "disabled",
        manifest::ReleaseMode::Grouped => "grouped",
        manifest::ReleaseMode::Independent => "independent",
    });
    doc["publish"]["enabled"] = toml_edit::value(manifest.publish.enabled);
    doc["deploy"]["enabled"] = toml_edit::value(manifest.deploy.enabled);
    Ok((Some(doc.to_string()), true))
}

fn should_migrate_overrides(root: &Path) -> bool {
    let new_path = root.join(overrides::PATH);
    if new_path.exists() {
        return false;
    }
    let legacy = root.join(overrides::LEGACY_PATH);
    legacy.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::workspace::filesystem as materialize;
    use std::cell::RefCell;
    use std::rc::Rc;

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
                    legacy_config: Config::load(root).expect("config"),
                    legacy_existed: false,
                    loaded_manifest: None,
                    loaded_overrides: ailura_standard::overrides::load(root).expect("overrides"),
                    existing_labels: None,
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
        fn load_existing(&self, root: &Path) -> Result<ExistingState, Error> {
            // reload fresh config (not Clone)
            Ok(ExistingState {
                legacy_config: Config::load(root)?,
                legacy_existed: self.existing.legacy_existed,
                loaded_manifest: None,
                loaded_overrides: ailura_standard::overrides::load(root)?,
                existing_labels: self.existing.existing_labels.clone(),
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
        ) -> Result<Vec<crate::infrastructure::templates::render::Rendered>, Error> {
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
            _rendered: Vec<crate::infrastructure::templates::render::Rendered>,
            target: &Path,
        ) -> Result<materialize::Plan, Error> {
            materialize::plan(snapshot, vec![], target)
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
            materialize::apply(plan, overwrite, dry_run, &mut sink)
        }
    }

    fn base_input(root: &Path, dry_run: bool) -> PrepareInput {
        PrepareInput {
            path: root.to_path_buf(),
            repo: "acme/standards".to_string(),
            source: SourceKind::Rev("v1.0.0".to_string()),
            selector: SourceSelector::Rev("v1.0.0".to_string()),
            decisions: AdoptionInput {
                codeowners: ailura_standard::domain::adoption::Decision::Absent,
                policy: ailura_standard::domain::adoption::Decision::Absent,
                status_comment: ailura_standard::domain::adoption::Decision::Absent,
                comment_author: ailura_standard::domain::adoption::Decision::Absent,
                comment_token: ailura_standard::domain::adoption::Decision::Absent,
                release: ailura_standard::domain::adoption::Decision::Absent,
                deploy: ailura_standard::domain::adoption::Decision::Absent,
                conventions: ailura_standard::domain::adoption::Decision::Absent,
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
        input.decisions.policy = ailura_standard::domain::adoption::Decision::Set(false);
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
        flags.decisions.deploy = ailura_standard::domain::adoption::Decision::Set(true);
        flags.decisions.release = ailura_standard::domain::adoption::Decision::Set("none".into());
        flags.decisions.policy = ailura_standard::domain::adoption::Decision::Set(false);

        let mut prompts = base_input(temp.path(), true);
        prompts.decisions.deploy = ailura_standard::domain::adoption::Decision::Set(true);
        prompts.decisions.release = ailura_standard::domain::adoption::Decision::Set("none".into());
        prompts.decisions.policy = ailura_standard::domain::adoption::Decision::Set(false);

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
        let manifest = ailura_standard::manifest::Manifest {
            schema_version: ailura_standard::manifest::SCHEMA_VERSION,
            modules: vec!["github-policy".to_string()],
            source: ailura_standard::manifest::Source {
                channel: ailura_standard::manifest::Channel::Rolling,
                version: None,
            },
            project: ailura_standard::manifest::Project {
                project_type: "single".into(),
            },
            module_options: vec![],
            release: ailura_standard::manifest::Release {
                mode: ailura_standard::manifest::ReleaseMode::Grouped,
            },
            publish: ailura_standard::manifest::Capability { enabled: false },
            deploy: ailura_standard::manifest::Capability { enabled: true },
        };
        ailura_standard::manifest::Manifest::save_new(temp.path(), &manifest)
            .expect("save manifest");
        // real overrides on disk
        std::fs::create_dir_all(temp.path().join(".ailura")).unwrap();
        std::fs::write(
            temp.path().join(".ailura/overrides.toml"),
            "[[labels.drop]]\nname = \"old\"\n",
        )
        .ok();
        let loaded_manifest = ailura_standard::manifest::Manifest::load(temp.path())
            .expect("load")
            .expect("present");
        let loaded_overrides = ailura_standard::overrides::load(temp.path()).expect("overrides");
        // overrides parsed (real file); content shape depends on parser, but load must succeed
        let _ = loaded_overrides.config;

        let adoption = ailura_standard::adoption::Adoption::from_config(
            &ailura_standard::config::Config::load(temp.path()).unwrap(),
            "acme/std",
        );
        // branch selected
        let scope_branch = crate::commands::shared::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: None,
            branch: true,
        };
        let (kind_b, _, _) = resolve_source_kind(&scope_branch, &adoption, Some(&loaded_manifest));
        assert!(matches!(
            kind_b,
            crate::application::sources::SourceKind::Branch
        ));
        // rev selected
        let scope_rev = crate::commands::shared::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: Some("v3.0.0".into()),
            branch: false,
        };
        let (kind_r, _, _) = resolve_source_kind(&scope_rev, &adoption, Some(&loaded_manifest));
        assert!(
            matches!(kind_r, crate::application::sources::SourceKind::Rev(ref v) if v=="v3.0.0")
        );
        // manifest rolling with no rev/branch falls back to Branch selector
        let scope_default = crate::commands::shared::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: None,
            branch: false,
        };
        let (_kind_d, sel_d, _) =
            resolve_source_kind(&scope_default, &adoption, Some(&loaded_manifest));
        assert!(matches!(
            sel_d,
            ailura_standard::domain::source::SourceSelector::Branch
        ));
    }

    #[test]
    fn resolve_source_kind_branch_and_rev() {
        let scope_branch = crate::commands::shared::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: None,
            branch: true,
        };
        let scope_rev = crate::commands::shared::scope::ScopeArgs {
            repo: Some("acme/std".into()),
            rev: Some("v2.0.0".into()),
            branch: false,
        };
        let temp = crate::test_support::TempDir::new();
        let adoption = ailura_standard::adoption::Adoption::from_config(
            &ailura_standard::config::Config::load(temp.path()).unwrap(),
            "acme/std",
        );
        let (kind_b, sel_b, _) = resolve_source_kind(&scope_branch, &adoption, None);
        assert!(matches!(
            kind_b,
            crate::application::sources::SourceKind::Branch
        ));
        assert!(matches!(
            sel_b,
            ailura_standard::domain::source::SourceSelector::Branch
        ));
        let (kind_r, sel_r, _) = resolve_source_kind(&scope_rev, &adoption, None);
        assert!(
            matches!(kind_r, crate::application::sources::SourceKind::Rev(ref v) if v=="v2.0.0")
        );
        assert!(
            matches!(sel_r, ailura_standard::domain::source::SourceSelector::Rev(ref v) if v=="v2.0.0")
        );
    }

    #[test]
    fn manifest_unknown_keys_preserved_on_update() {
        let temp = crate::test_support::TempDir::new();
        // Create a valid manifest via domain, then inject unknown key.
        let manifest = ailura_standard::manifest::Manifest {
            schema_version: ailura_standard::manifest::SCHEMA_VERSION,
            modules: vec!["github-policy".to_string()],
            source: ailura_standard::manifest::Source {
                channel: ailura_standard::manifest::Channel::Release,
                version: Some("0.1.0".into()),
            },
            project: ailura_standard::manifest::Project {
                project_type: "single".into(),
            },
            module_options: vec![],
            release: ailura_standard::manifest::Release {
                mode: ailura_standard::manifest::ReleaseMode::Disabled,
            },
            publish: ailura_standard::manifest::Capability { enabled: false },
            deploy: ailura_standard::manifest::Capability { enabled: false },
        };
        ailura_standard::manifest::Manifest::save_new(temp.path(), &manifest).expect("save");
        // find saved manifest
        let p = temp.path().join(ailura_standard::manifest::PATH);
        let mut text = std::fs::read_to_string(&p).unwrap();
        text.push_str("\n[custom]\nkeep = \"yes\"\n");
        std::fs::write(&p, text).unwrap();

        let ws = FakeWorkspace::new(temp.path());
        let mut existing = ws.load_existing(temp.path()).expect("existing");
        existing.loaded_manifest = Some(
            ailura_standard::manifest::Manifest::load(temp.path())
                .expect("load")
                .expect("manifest"),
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
