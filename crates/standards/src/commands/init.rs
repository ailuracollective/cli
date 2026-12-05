use std::io::Write;

use cli_core::{
    Authorization, CommandContext, CommandMetadata, CommandResult, OutputFormat,
    PlannedCapabilities, PlannedCommand, RenderOutput,
};
use serde::Serialize;

use crate::application::adoption::{self, AdoptionPlan, ApplyOutcome};
use crate::commands::adoption::{self as adoption_support, AdoptionArgs, AdoptionHandoff};
use crate::commands::inputs::adoption::AdoptionInput;

use std::sync::Arc;

use crate::application::adoption::{SourcePort, WorkspacePort};

pub struct Init {
    workspace: Arc<dyn WorkspacePort>,
    source: Arc<dyn SourcePort>,
}

impl Init {
    pub fn with_ports(workspace: Arc<dyn WorkspacePort>, source: Arc<dyn SourcePort>) -> Self {
        Self { workspace, source }
    }
}

pub type InitArgs = AdoptionArgs;

#[derive(Debug, Clone, Serialize)]
pub struct InitSimulation {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub applied: bool,
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InitOutput {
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

impl RenderOutput for InitSimulation {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        writeln!(stdout, "dry-run: init plan evaluated for {}", self.path)?;
        Ok(())
    }
}

impl RenderOutput for InitOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        let msg = if self.dry_run {
            format!("dry-run: init plan evaluated for {}", self.path)
        } else {
            format!("initialized standards in {}", self.path)
        };
        writeln!(stdout, "{msg}")?;
        Ok(())
    }
}

impl PlannedCommand for Init {
    type Input = InitArgs;
    type Plan = AdoptionPlan;
    type Output = InitOutput;
    type Simulation = InitSimulation;
    type Handoff = AdoptionHandoff;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new(
            "init",
            "Adopt the standard here: install its artifacts and record the adoption.",
        )
        .with_aliases(&["i"])
    }

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json]
    }

    fn capabilities() -> PlannedCapabilities {
        AdoptionInput::capabilities()
    }

    fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization {
        input.input.authorization(ctx)
    }

    fn prepare(
        &self,
        input: Self::Input,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Plan> {
        adoption_support::prepare_adoption(
            "init",
            &input.scope,
            &input.input,
            ctx,
            self.workspace.as_ref(),
            self.source.as_ref(),
        )
    }

    fn simulate(
        &self,
        plan: &Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Simulation> {
        let (created, updated, unchanged) = plan.file_plan.counts();
        Ok(InitSimulation {
            command: "init",
            path: plan.path.display().to_string(),
            dry_run: true,
            applied: false,
            created,
            updated,
            unchanged,
            conflicts: plan_conflicts(plan),
            warnings: plan.warnings.clone(),
        })
    }

    fn apply(
        &self,
        plan: Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        match adoption::apply(self.workspace.as_ref(), plan, "init") {
            Ok(outcome) => {
                if !outcome.report.conflicts.is_empty() {
                    let out = output_from(outcome);
                    let msg = format!(
                        "{} file(s) differ from the standard; re-run with --force to overwrite them",
                        out.conflicts.len()
                    );
                    return Err(adoption_support::adoption_failure(
                        "conflicts",
                        msg.clone(),
                        out,
                        vec![msg],
                    ));
                }
                Ok(output_from(outcome))
            }
            Err((e, report)) => {
                let msg = e.to_string();
                let code = adoption_support::command_error_from(e).code().to_string();
                let partial = InitOutput {
                    command: "init",
                    path: report.path,
                    dry_run: report.dry_run,
                    applied: report.applied,
                    changed: report.changed,
                    created: report.created,
                    updated: report.updated,
                    unchanged: report.unchanged,
                    conflicts: report.conflicts,
                    warnings: report.warnings,
                };
                let text = format!(
                    "apply failed after partial state (created={}, updated={}): {}",
                    partial.created, partial.updated, msg
                );
                Err(adoption_support::adoption_failure(
                    code,
                    msg,
                    partial,
                    vec![text],
                ))
            }
        }
    }

    fn prepare_handoff(
        &self,
        plan: &Self::Plan,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Handoff> {
        let _ = ctx;
        Ok(AdoptionHandoff {
            selection: plan.handoff,
            text: plan.handoff_text.clone(),
        })
    }

    fn emit_handoff(
        &self,
        handoff: Self::Handoff,
        _output: &Self::Output,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<()> {
        adoption_support::emit_handoff(handoff, ctx)
    }
}

fn plan_conflicts(plan: &AdoptionPlan) -> Vec<String> {
    plan.file_plan
        .conflicts()
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn output_from(outcome: ApplyOutcome) -> InitOutput {
    let r = outcome.report;
    InitOutput {
        command: "init",
        path: r.path,
        dry_run: r.dry_run,
        applied: r.applied,
        changed: r.changed,
        created: r.created,
        updated: r.updated,
        unchanged: r.unchanged,
        conflicts: r.conflicts,
        warnings: r.warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::application::adoption::{
        ExistingState, HandoffSelection, SnapshotContent, SourcePort, WorkspacePort,
    };
    use crate::application::ports::SnapshotLocation as Snapshot;
    use crate::commands::inputs::scope::ScopeArgs;
    use crate::domain::source::Source;
    use cli_core::{CommandContext, OutputFormat, PlannedCommand, Services};
    use std::sync::Arc;

    struct FakeWorkspace {
        apply_calls: std::sync::Mutex<usize>,
        writes: std::sync::Mutex<usize>,
    }
    impl FakeWorkspace {
        fn new() -> Self {
            Self {
                apply_calls: std::sync::Mutex::new(0),
                writes: std::sync::Mutex::new(0),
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

        fn load_existing(&self, root: &std::path::Path) -> Result<ExistingState, Error> {
            Ok(ExistingState {
                legacy_adoption: crate::domain::adoption::AdoptionManifest::from_config(
                    &crate::infrastructure::migration::legacy_config::Config::load(root)?,
                    "",
                ),
                legacy_repo: None,
                legacy_existed: false,
                loaded_manifest: None,
                loaded_overrides: crate::infrastructure::documents::overrides::load(root)?.config,
                existing_labels: None,
                migrate_legacy_overrides: false,
            })
        }
        fn load_snapshot_content(
            &self,
            _snapshot: &Snapshot,
            _handoff: HandoffSelection,
        ) -> Result<SnapshotContent, Error> {
            Ok(SnapshotContent {
                labels_yaml_core: vec![],
                handoff_text: None,
            })
        }
        fn validate_render(
            &self,
            _snapshot: &Snapshot,
            _adoption: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            Ok(())
        }
        fn render_templates(
            &self,
            _snapshot: &Snapshot,
            _adoption: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<Vec<crate::application::materialization::Rendered>, Error> {
            Ok(vec![])
        }
        fn write_file(&self, _path: &std::path::Path, _bytes: &[u8]) -> Result<(), Error> {
            *self.writes.lock().unwrap() += 1;
            Ok(())
        }
        fn migrate_overrides(&self, _root: &std::path::Path) -> Result<(), Error> {
            Ok(())
        }
        fn save_legacy_adoption(
            &self,
            _root: &std::path::Path,
            _adoption: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            Ok(())
        }
        fn plan_materialization(
            &self,
            snapshot: &Snapshot,
            _rendered: Vec<crate::application::materialization::Rendered>,
            target: &std::path::Path,
        ) -> Result<crate::application::materialization::Plan, Error> {
            crate::infrastructure::workspace::filesystem::plan(snapshot, vec![], target)
        }
        fn apply_materialization(
            &self,
            plan: crate::application::materialization::Plan,
            overwrite: bool,
            dry_run: bool,
        ) -> Result<crate::application::materialization::Report, Error> {
            *self.apply_calls.lock().unwrap() += 1;
            let mut sink: Vec<u8> = Vec::new();
            crate::infrastructure::workspace::filesystem::apply(plan, overwrite, dry_run, &mut sink)
        }
    }
    struct FakeSource {
        root: std::path::PathBuf,
    }
    impl SourcePort for FakeSource {
        fn resolve(
            &self,
            _repo: &str,
            _source: &Source,
            _dry_run: bool,
        ) -> Result<(Snapshot, String, String), Error> {
            Ok((
                Snapshot::new(String::from("acme/standards@v1.0.0"), self.root.clone()),
                "v1.0.0".to_string(),
                "abc123".to_string(),
            ))
        }
    }

    fn base_scope() -> ScopeArgs {
        ScopeArgs {
            repo: Some("acme/standards".into()),
            rev: Some("v1.0.0".into()),
            branch: false,
        }
    }

    #[test]
    fn dry_run_simulation_reports_applied_false_no_mutation() {
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(FakeWorkspace::new());
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: true,
                no_handoff: true,
                ..Default::default()
            },
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let plan = PlannedCommand::prepare(&init, input, &mut ctx).expect("prepare");
        let sim = PlannedCommand::simulate(&init, &plan, &mut ctx).expect("simulate");
        assert!(sim.dry_run);
        assert!(!sim.applied);
        assert_eq!(*ws.apply_calls.lock().unwrap(), 0);
        assert_eq!(*ws.writes.lock().unwrap(), 0);
    }

    #[test]
    fn acceptance_dry_run_deploy_no_release_reports_applied_false() {
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(FakeWorkspace::new());
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: true,
                no_handoff: true,
                deploy: true,
                no_release: true,
                ..Default::default()
            },
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let plan = PlannedCommand::prepare(&init, input, &mut ctx).expect("prepare");
        assert!(plan.adoption.deploy);
        assert_eq!(plan.adoption.release, "none");
        let sim = PlannedCommand::simulate(&init, &plan, &mut ctx).expect("simulate");
        assert!(sim.dry_run);
        assert!(!sim.applied);
        assert_eq!(*ws.apply_calls.lock().unwrap(), 0);
    }

    #[test]
    fn cancellation_before_apply_does_not_mutate() {
        struct CancelPrompter;
        impl cli_core::Prompter for CancelPrompter {
            fn text(&self, _l: &str, _d: Option<&str>) -> Result<String, cli_core::PromptError> {
                Err(cli_core::PromptError::Cancelled)
            }
            fn confirm(&self, _l: &str, _d: bool) -> Result<bool, cli_core::PromptError> {
                Err(cli_core::PromptError::Cancelled)
            }
            fn select(
                &self,
                _l: &str,
                _o: &[&str],
                _d: usize,
            ) -> Result<usize, cli_core::PromptError> {
                Err(cli_core::PromptError::Cancelled)
            }
        }
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(FakeWorkspace::new());
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        // interactive mode triggers prompts; prompter cancels
        let input = InitArgs {
            scope: ScopeArgs {
                repo: Some("acme/standards".into()),
                rev: None,
                branch: false,
            },
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                interactive: true,
                non_interactive: false,
                ..Default::default()
            },
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let services = Services {
            prompter: Some(&CancelPrompter),
            is_tty: true,
            ..Services::default()
        };
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services,
        };
        let res = PlannedCommand::prepare(&init, input, &mut ctx);
        assert!(res.is_err());
        assert_eq!(*ws.apply_calls.lock().unwrap(), 0);
        assert_eq!(*ws.writes.lock().unwrap(), 0);
    }

    #[test]
    fn registry_acceptance_argv_shape_dry_run_deploy_no_release_json() {
        // S9: alu s i --ni -d --deploy --no-release -o json
        use clap::Parser;
        #[derive(clap::Parser)]
        struct Wrap {
            #[command(flatten)]
            input: crate::commands::inputs::adoption::AdoptionInput,
        }
        let w = Wrap::try_parse_from(["alu", "--ni", "-d", "--deploy", "--no-release"]).unwrap();
        assert!(w.input.non_interactive);
        assert!(w.input.dry_run);
        assert!(w.input.deploy);
        assert!(w.input.no_release);
    }

    #[test]
    fn historical_aliases_handoff_flags_parse_end_to_end() {
        use clap::Parser;
        #[derive(clap::Parser)]
        struct Wrap {
            #[command(flatten)]
            input: crate::commands::inputs::adoption::AdoptionInput,
        }
        let w = Wrap::try_parse_from(["alu", "--clipboard"]).unwrap();
        assert!(w.input.clipboard);
        let w = Wrap::try_parse_from(["alu", "--no-handoff"]).unwrap();
        assert!(w.input.no_handoff);
    }

    #[test]
    fn update_dry_run_simulation_no_mutation() {
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(FakeWorkspace::new());
        let update = crate::commands::update::Update::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = crate::commands::update::UpdateArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: true,
                no_handoff: true,
                ..Default::default()
            },
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let plan = PlannedCommand::prepare(&update, input, &mut ctx).expect("prepare");
        let sim = PlannedCommand::simulate(&update, &plan, &mut ctx).expect("simulate");
        assert!(sim.dry_run);
        assert!(!sim.applied);
        assert_eq!(*ws.apply_calls.lock().unwrap(), 0);
    }

    struct FailApplyWorkspace(FakeWorkspace);
    impl WorkspacePort for FailApplyWorkspace {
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

        fn load_existing(
            &self,
            root: &std::path::Path,
        ) -> Result<crate::application::adoption::ExistingState, Error> {
            self.0.load_existing(root)
        }
        fn load_snapshot_content(
            &self,
            s: &Snapshot,
            h: HandoffSelection,
        ) -> Result<crate::application::adoption::SnapshotContent, Error> {
            self.0.load_snapshot_content(s, h)
        }
        fn validate_render(
            &self,
            s: &Snapshot,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            self.0.validate_render(s, a)
        }
        fn render_templates(
            &self,
            s: &Snapshot,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<Vec<crate::application::materialization::Rendered>, Error> {
            self.0.render_templates(s, a)
        }
        fn write_file(&self, p: &std::path::Path, b: &[u8]) -> Result<(), Error> {
            self.0.write_file(p, b)
        }
        fn migrate_overrides(&self, r: &std::path::Path) -> Result<(), Error> {
            self.0.migrate_overrides(r)
        }
        fn save_legacy_adoption(
            &self,
            r: &std::path::Path,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            self.0.save_legacy_adoption(r, a)
        }
        fn plan_materialization(
            &self,
            snapshot: &Snapshot,
            rendered: Vec<crate::application::materialization::Rendered>,
            target: &std::path::Path,
        ) -> Result<crate::application::materialization::Plan, Error> {
            self.0.plan_materialization(snapshot, rendered, target)
        }
        fn apply_materialization(
            &self,
            _plan: crate::application::materialization::Plan,
            _overwrite: bool,
            _dry_run: bool,
        ) -> Result<crate::application::materialization::Report, Error> {
            Err(Error::Remote("boom".to_string()))
        }
    }

    struct ConflictReportWorkspace(FakeWorkspace);
    impl WorkspacePort for ConflictReportWorkspace {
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

        fn load_existing(
            &self,
            root: &std::path::Path,
        ) -> Result<crate::application::adoption::ExistingState, Error> {
            self.0.load_existing(root)
        }
        fn load_snapshot_content(
            &self,
            s: &Snapshot,
            h: HandoffSelection,
        ) -> Result<crate::application::adoption::SnapshotContent, Error> {
            self.0.load_snapshot_content(s, h)
        }
        fn validate_render(
            &self,
            s: &Snapshot,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            self.0.validate_render(s, a)
        }
        fn render_templates(
            &self,
            s: &Snapshot,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<Vec<crate::application::materialization::Rendered>, Error> {
            self.0.render_templates(s, a)
        }
        fn write_file(&self, p: &std::path::Path, b: &[u8]) -> Result<(), Error> {
            self.0.write_file(p, b)
        }
        fn migrate_overrides(&self, r: &std::path::Path) -> Result<(), Error> {
            self.0.migrate_overrides(r)
        }
        fn save_legacy_adoption(
            &self,
            r: &std::path::Path,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            self.0.save_legacy_adoption(r, a)
        }
        fn plan_materialization(
            &self,
            snapshot: &Snapshot,
            rendered: Vec<crate::application::materialization::Rendered>,
            target: &std::path::Path,
        ) -> Result<crate::application::materialization::Plan, Error> {
            self.0.plan_materialization(snapshot, rendered, target)
        }
        fn apply_materialization(
            &self,
            _plan: crate::application::materialization::Plan,
            _overwrite: bool,
            _dry_run: bool,
        ) -> Result<crate::application::materialization::Report, Error> {
            Ok(crate::application::materialization::Report {
                created: 0,
                updated: 0,
                unchanged: 1,
                conflicts: vec![".github/workflows/policy.yml".to_string()],
                applied: vec![],
            })
        }
    }

    #[derive(Clone)]
    struct RecordingWorkspace {
        inner: Arc<FakeWorkspace>,
        log: Arc<std::sync::Mutex<Vec<String>>>,
        conflict: bool,
    }
    impl WorkspacePort for RecordingWorkspace {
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

        fn load_existing(
            &self,
            root: &std::path::Path,
        ) -> Result<crate::application::adoption::ExistingState, Error> {
            self.inner.load_existing(root)
        }
        fn load_snapshot_content(
            &self,
            s: &Snapshot,
            h: HandoffSelection,
        ) -> Result<crate::application::adoption::SnapshotContent, Error> {
            self.inner.load_snapshot_content(s, h)
        }
        fn validate_render(
            &self,
            s: &Snapshot,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            self.inner.validate_render(s, a)
        }
        fn render_templates(
            &self,
            s: &Snapshot,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<Vec<crate::application::materialization::Rendered>, Error> {
            self.inner.render_templates(s, a)
        }
        fn write_file(&self, p: &std::path::Path, b: &[u8]) -> Result<(), Error> {
            self.inner.write_file(p, b)
        }
        fn migrate_overrides(&self, r: &std::path::Path) -> Result<(), Error> {
            self.inner.migrate_overrides(r)
        }
        fn save_legacy_adoption(
            &self,
            r: &std::path::Path,
            a: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), Error> {
            self.inner.save_legacy_adoption(r, a)
        }
        fn plan_materialization(
            &self,
            snapshot: &Snapshot,
            rendered: Vec<crate::application::materialization::Rendered>,
            target: &std::path::Path,
        ) -> Result<crate::application::materialization::Plan, Error> {
            self.inner.plan_materialization(snapshot, rendered, target)
        }
        fn apply_materialization(
            &self,
            _plan: crate::application::materialization::Plan,
            _overwrite: bool,
            _dry_run: bool,
        ) -> Result<crate::application::materialization::Report, Error> {
            self.log.lock().unwrap().push("apply".to_string());
            if self.conflict {
                Ok(crate::application::materialization::Report {
                    created: 0,
                    updated: 0,
                    unchanged: 0,
                    conflicts: vec!["x".into()],
                    applied: vec![],
                })
            } else {
                Ok(crate::application::materialization::Report::default())
            }
        }
    }

    #[test]
    fn handoff_prepared_before_apply_and_emitted_after() {
        let temp = crate::test_support::TempDir::new();
        let log = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let ws = Arc::new(RecordingWorkspace {
            inner: Arc::new(FakeWorkspace::new()),
            log: log.clone(),
            conflict: false,
        });
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: false,
                no_handoff: true,
                ..AdoptionInput::default()
            },
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let plan = PlannedCommand::prepare(&init, input, &mut ctx).expect("prepare");
        // handoff selected before apply (carried in plan)
        let handoff = PlannedCommand::prepare_handoff(&init, &plan, &mut ctx).expect("handoff");
        log.lock().unwrap().push("prepare_handoff".to_string());
        let outv = PlannedCommand::apply(&init, plan, &mut ctx).expect("apply");
        // emit after apply
        PlannedCommand::emit_handoff(&init, handoff, &outv, &mut ctx).expect("emit");
        log.lock().unwrap().push("emit_handoff".to_string());
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[
                "prepare_handoff".to_string(),
                "apply".to_string(),
                "emit_handoff".to_string()
            ]
        );
    }

    #[test]
    fn force_flag_controls_overwrite_yes_only_authorization() {
        // force=false with conflicts => reported conflict, no applied
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(RecordingWorkspace {
            inner: Arc::new(FakeWorkspace::new()),
            log: Arc::new(std::sync::Mutex::new(vec![])),
            conflict: true,
        });
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: false,
                no_handoff: true,
                force: false,
                yes: true,
                ..AdoptionInput::default()
            },
        };
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let auth = Init::authorization(&input, &ctx);
        assert!(auth.yes);
        assert!(!auth.force);
        let plan = PlannedCommand::prepare(&init, input, &mut ctx).expect("prepare");
        assert!(!plan.force);
        let res = PlannedCommand::apply(&init, plan, &mut ctx);
        assert!(res.is_err());
        let failure = res.unwrap_err();
        let doc = failure.details().expect("structured failure");
        assert!(out.is_empty());
        assert_eq!(doc["status"], "failed");
        assert_eq!(doc["error"]["code"], "conflicts");

        // force=true => no conflict path taken by our fake? our fake always conflicts when conflict=true;
        // so test force is carried in plan/authorization.
        let temp2 = crate::test_support::TempDir::new();
        let ws2 = Arc::new(RecordingWorkspace {
            inner: Arc::new(FakeWorkspace::new()),
            log: Arc::new(std::sync::Mutex::new(vec![])),
            conflict: false,
        });
        let init2 = Init::with_ports(
            ws2,
            Arc::new(FakeSource {
                root: temp2.path().to_path_buf(),
            }),
        );
        let input2 = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp2.path().to_path_buf(),
                non_interactive: true,
                dry_run: false,
                no_handoff: true,
                force: true,
                yes: false,
                ..AdoptionInput::default()
            },
        };
        let mut out2 = Vec::new();
        let mut err2 = Vec::new();
        let mut ctx2 = CommandContext {
            stdout: &mut out2,
            stderr: &mut err2,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let auth2 = Init::authorization(&input2, &ctx2);
        assert!(auth2.force);
        assert!(!auth2.yes);
        let plan2 = PlannedCommand::prepare(&init2, input2, &mut ctx2).expect("prepare");
        assert!(plan2.force);
    }

    #[test]
    fn conflict_emits_one_json_failed_document_with_real_state() {
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(ConflictReportWorkspace(FakeWorkspace::new()));
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: false,
                no_handoff: true,
                ..AdoptionInput::default()
            },
        };
        let mut out_buf = Vec::new();
        let mut err_buf = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out_buf,
            stderr: &mut err_buf,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let plan = PlannedCommand::prepare(&init, input, &mut ctx).expect("prepare");
        let res = PlannedCommand::apply(&init, plan, &mut ctx);
        assert!(res.is_err());
        let cmd_err = res.unwrap_err();
        let doc = cmd_err.details().expect("structured failure");
        assert!(out_buf.is_empty());
        assert_eq!(doc["status"], "failed");
        assert_eq!(doc["report"]["applied"], false);
        assert_eq!(
            doc["report"]["conflicts"][0],
            ".github/workflows/policy.yml"
        );
        assert_eq!(doc["error"]["code"], "conflicts");
        assert!(err_buf.is_empty());
    }

    #[test]
    fn partial_apply_failure_emits_one_json_failed_document() {
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(FailApplyWorkspace(FakeWorkspace::new()));
        let init = Init::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = InitArgs {
            scope: base_scope(),
            input: AdoptionInput {
                path: temp.path().to_path_buf(),
                non_interactive: true,
                dry_run: false,
                no_handoff: true,
                ..Default::default()
            },
        };
        let mut out_buf = Vec::new();
        let mut err_buf = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out_buf,
            stderr: &mut err_buf,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let plan = PlannedCommand::prepare(&init, input, &mut ctx).expect("prepare");
        let res = PlannedCommand::apply(&init, plan, &mut ctx);
        assert!(res.is_err());
        let cmd_err = res.unwrap_err();
        let doc = cmd_err.details().expect("structured failure");
        assert!(out_buf.is_empty());
        assert_eq!(doc["status"], "failed");
        assert_eq!(doc["report"]["applied"], false);
        assert_eq!(doc["report"]["command"], "init");
        assert!(doc["error"]["message"].as_str().unwrap().contains("boom"));
        assert!(err_buf.is_empty()); // stderr not used for json failure
    }
}
