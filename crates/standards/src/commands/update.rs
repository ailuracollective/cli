use std::io::Write;

use cli_core::{
    Authorization, CommandContext, CommandMetadata, CommandResult, OutputFormat,
    PlannedCapabilities, PlannedCommand, RenderOutput,
};
use serde::Serialize;

use crate::application::adoption::{self, AdoptionPlan, SourcePort, WorkspacePort};
use crate::commands::adoption::AdoptionArgs;
use crate::commands::adoption::{self as adoption_support, AdoptionHandoff};
use crate::commands::inputs::adoption::AdoptionInput;
use std::sync::Arc;

pub struct Update {
    workspace: Arc<dyn WorkspacePort>,
    source: Arc<dyn SourcePort>,
}
impl Update {
    pub fn with_ports(workspace: Arc<dyn WorkspacePort>, source: Arc<dyn SourcePort>) -> Self {
        Self { workspace, source }
    }
}

pub type UpdateArgs = AdoptionArgs;

#[derive(Debug, Clone, Serialize)]
pub struct UpdateSimulation {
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
pub struct UpdateOutput {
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

impl RenderOutput for UpdateSimulation {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        writeln!(stdout, "dry-run: update plan evaluated for {}", self.path)?;
        Ok(())
    }
}
impl RenderOutput for UpdateOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        let msg = if self.dry_run {
            format!("dry-run: update plan evaluated for {}", self.path)
        } else {
            format!("updated standards in {}", self.path)
        };
        writeln!(stdout, "{msg}")?;
        Ok(())
    }
}

impl PlannedCommand for Update {
    type Input = UpdateArgs;
    type Plan = AdoptionPlan;
    type Output = UpdateOutput;
    type Simulation = UpdateSimulation;
    type Handoff = AdoptionHandoff;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new(
            "update",
            "Update an existing adoption while preserving local configuration and authorized deviations.",
        )
        .with_aliases(&["u"])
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
            "update",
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
        Ok(UpdateSimulation {
            command: "update",
            path: plan.path.display().to_string(),
            dry_run: true,
            applied: false,
            created,
            updated,
            unchanged,
            conflicts: plan
                .file_plan
                .conflicts()
                .into_iter()
                .map(str::to_string)
                .collect(),
            warnings: plan.warnings.clone(),
        })
    }
    fn apply(
        &self,
        plan: Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        match adoption::apply(self.workspace.as_ref(), plan, "update") {
            Ok(outcome) => {
                let r = outcome.report;
                let out = UpdateOutput {
                    command: "update",
                    path: r.path,
                    dry_run: r.dry_run,
                    applied: r.applied,
                    changed: r.changed,
                    created: r.created,
                    updated: r.updated,
                    unchanged: r.unchanged,
                    conflicts: r.conflicts,
                    warnings: r.warnings,
                };
                if !out.conflicts.is_empty() {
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
                Ok(out)
            }
            Err((e, report)) => {
                let msg = e.to_string();
                let code = adoption_support::command_error_from(e).code().to_string();
                let partial = UpdateOutput {
                    command: "update",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::adoption::{
        ExistingState, HandoffSelection, SnapshotContent, SourcePort, WorkspacePort,
    };
    use crate::application::ports::SnapshotLocation as Snapshot;
    use crate::commands::inputs::adoption::AdoptionInput;
    use crate::commands::inputs::scope::ScopeArgs;
    use crate::domain::source::Source;
    use cli_core::{CommandContext, OutputFormat, PlannedCommand, Services};
    use std::sync::Arc;

    struct FakeWorkspace {
        apply_calls: std::sync::Mutex<usize>,
    }
    impl FakeWorkspace {
        fn new() -> Self {
            Self {
                apply_calls: std::sync::Mutex::new(0),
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

        fn load_existing(&self, root: &std::path::Path) -> Result<ExistingState, crate::Error> {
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
        ) -> Result<SnapshotContent, crate::Error> {
            Ok(SnapshotContent {
                labels_yaml_core: vec![],
                handoff_text: None,
            })
        }
        fn validate_render(
            &self,
            _snapshot: &Snapshot,
            _adoption: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), crate::Error> {
            Ok(())
        }
        fn render_templates(
            &self,
            _snapshot: &Snapshot,
            _adoption: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<Vec<crate::application::materialization::Rendered>, crate::Error> {
            Ok(vec![])
        }
        fn write_file(&self, _path: &std::path::Path, _bytes: &[u8]) -> Result<(), crate::Error> {
            Ok(())
        }
        fn migrate_overrides(&self, _root: &std::path::Path) -> Result<(), crate::Error> {
            Ok(())
        }
        fn save_legacy_adoption(
            &self,
            _root: &std::path::Path,
            _adoption: &crate::domain::adoption::AdoptionManifest,
        ) -> Result<(), crate::Error> {
            Ok(())
        }
        fn plan_materialization(
            &self,
            snapshot: &Snapshot,
            _rendered: Vec<crate::application::materialization::Rendered>,
            target: &std::path::Path,
        ) -> Result<crate::application::materialization::Plan, crate::Error> {
            crate::infrastructure::workspace::filesystem::plan(snapshot, vec![], target)
        }
        fn apply_materialization(
            &self,
            plan: crate::application::materialization::Plan,
            overwrite: bool,
            dry_run: bool,
        ) -> Result<crate::application::materialization::Report, crate::Error> {
            *self.apply_calls.lock().unwrap() += 1;
            let mut sink = Vec::new();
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
        ) -> Result<(Snapshot, String, String), crate::Error> {
            Ok((
                Snapshot::new(String::from("acme/standards@v1.0.0"), self.root.clone()),
                "v1.0.0".to_string(),
                "abc123".to_string(),
            ))
        }
    }

    #[test]
    fn update_dry_run_no_mutation() {
        let temp = crate::test_support::TempDir::new();
        let ws = Arc::new(FakeWorkspace::new());
        let cmd = Update::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                root: temp.path().to_path_buf(),
            }),
        );
        let input = UpdateArgs {
            scope: ScopeArgs {
                repo: Some("acme/standards".into()),
                rev: Some("v1.0.0".into()),
                branch: false,
            },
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
        let plan = PlannedCommand::prepare(&cmd, input, &mut ctx).expect("prepare");
        let sim = PlannedCommand::simulate(&cmd, &plan, &mut ctx).expect("simulate");
        assert!(sim.dry_run);
        assert!(!sim.applied);
        assert_eq!(*ws.apply_calls.lock().unwrap(), 0);
    }
}
