use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use cli_core::{
    Authorization, CommandContext, CommandError, CommandMetadata, CommandResult, OutputFormat,
    PlannedCapabilities, PlannedCommand, RenderOutput,
};
use serde::Serialize;

use crate::Error;
use crate::application::synchronization::{
    self, PrepareSyncInput, SyncPlan, SyncRemotePort, SyncWorkspacePort, TargetDecision, TargetRepo,
};
use crate::commands::shared::scope::RefArgs;
use crate::standard::labels::{self, DeleteReport, Label, SyncAction, SyncReport};

pub mod action;
pub(crate) mod ext;
pub(crate) mod input;
mod report;

pub struct Sync {
    workspace: Arc<dyn SyncWorkspacePort>,
    remote: Arc<dyn SyncRemotePort>,
}

impl Default for Sync {
    fn default() -> Self {
        Self::new()
    }
}

impl Sync {
    pub fn new() -> Self {
        Self {
            workspace: Arc::new(FsSyncWorkspace),
            remote: Arc::new(GhSyncRemote),
        }
    }

    pub fn with_ports(
        workspace: Arc<dyn SyncWorkspacePort>,
        remote: Arc<dyn SyncRemotePort>,
    ) -> Self {
        Self { workspace, remote }
    }
}

pub struct FsSyncWorkspace;
impl SyncWorkspacePort for FsSyncWorkspace {
    fn read_labels_file(&self, path: &std::path::Path) -> Result<String, Error> {
        std::fs::read_to_string(path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                Error::LabelManifest {
                    reason: format!(
                        "{} not found; run `standards init` or `standards update` first",
                        path.display()
                    ),
                }
            } else {
                Error::Io(err)
            }
        })
    }
    fn current_target_repo(&self) -> Option<String> {
        ext::target::current_target_repo()
    }
}

pub struct GhSyncRemote;
impl SyncRemotePort for GhSyncRemote {
    fn list(&self, repo: &str) -> Result<Vec<String>, Error> {
        crate::infrastructure::github::labels::list_remote_labels(repo).map_err(Into::into)
    }
    fn sync(&self, repo: &str, labels: &[Label], remote: &[String]) -> SyncReport {
        crate::infrastructure::github::labels::sync(repo, labels, remote)
    }
    fn delete_planned(&self, repo: &str, planned: &[String]) -> DeleteReport {
        crate::infrastructure::github::labels::delete_planned(repo, planned)
    }
}

#[derive(clap::Args)]
pub struct SyncArgs {
    #[command(flatten)]
    pub refs: RefArgs,
    #[command(flatten)]
    pub request: crate::SyncRequest,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<bool>,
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
}

impl RenderOutput for SyncSimulation {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        writeln!(
            stdout,
            "dry-run summary: {} to sync ({} create, {} update), {} to delete, 0 failed",
            self.selected, self.create, self.update, self.delete
        )?;
        writeln!(stdout, "dry run: no remote labels changed")
    }
}

impl RenderOutput for SyncOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        if self.cancelled == Some(true) {
            writeln!(stdout, "deletion cancelled; no remote labels were changed")?;
            writeln!(stdout, "summary: 0 synced, 0 deleted, 0 failed")?;
            return Ok(());
        }
        writeln!(
            stdout,
            "summary: {} synced ({} created, {} updated), {} deleted, {} failed",
            self.synced, self.created, self.updated, self.deleted, self.failed
        )
    }
}

impl PlannedCommand for Sync {
    type Input = SyncArgs;
    type Plan = SyncPlan;
    type Output = SyncOutput;
    type Simulation = SyncSimulation;
    type Handoff = ();

    fn metadata() -> CommandMetadata {
        CommandMetadata::new(
            "sync",
            "Sync standard labels from the repository's final .github/labels.yml.",
        )
        .with_aliases(&["sy"])
    }

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json]
    }

    fn capabilities() -> PlannedCapabilities {
        PlannedCapabilities {
            dry_run: true,
            confirm: true,
            force: true,
        }
    }

    fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization {
        Authorization {
            dry_run: input.request.dry_run,
            force: input.request.force,
            yes: input.request.yes,
            interactive: ctx.services.is_tty && !input.request.non_interactive,
        }
    }

    fn prepare(
        &self,
        input: Self::Input,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Plan> {
        if input.refs.branch || input.refs.rev.is_some() {
            return Err(CommandError::invalid_usage(
                "standards sync uses the repository's final .github/labels.yml only; --branch/--rev are not supported",
            ));
        }
        let mode = cli_core::resolve_mode(
            input.request.interactive,
            input.request.non_interactive,
            ctx.services.is_tty,
        )
        .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
        let interactive = matches!(mode, cli_core::InteractionMode::Interactive);

        let current = self.workspace.current_target_repo();
        let named = input
            .request
            .repo
            .as_deref()
            .map(ext::target::parse_target_repo)
            .transpose()
            .map_err(|e| e.to_command_error())?;

        let target = match synchronization::resolve_target(
            named.clone(),
            input.request.target,
            current.clone(),
        ) {
            TargetDecision::Use(t) => t,
            TargetDecision::Ask {
                named: n,
                current: c,
            } => {
                if n.is_empty() && c.is_empty() {
                    return Err(Error::NoTargetRepo.to_command_error());
                }
                // named provided, no current repo, but --target current requested
                if c.is_empty() {
                    return Err(Error::NoTargetRepo.to_command_error());
                }
                // no named but current missing was handled above; here both exist => mismatch
                if !interactive {
                    return Err(Error::TargetMismatch {
                        named: n,
                        current: c,
                    }
                    .to_command_error());
                }
                writeln!(
                    ctx.stderr,
                    "warning: named repository {n} differs from current origin {c}"
                )
                .map_err(CommandError::from)?;
                let choices = [
                    format!("current: {c} (load local config)"),
                    format!("named: {n} (omit local config)"),
                ];
                let choice_refs: Vec<&str> = choices.iter().map(|s| s.as_str()).collect();
                let prompter = ctx.services.prompter.ok_or_else(|| {
                    CommandError::runtime(
                        "prompt_unavailable",
                        "interactive mode requires a prompter",
                    )
                })?;
                let idx = prompter
                    .select("Which repository should be synced?", &choice_refs, 0)
                    .map_err(|err| match err {
                        cli_core::PromptError::Cancelled => {
                            crate::Error::Prompt("cancelled".to_string()).to_command_error()
                        }
                        cli_core::PromptError::NoTerminal => {
                            crate::Error::NoTerminal.to_command_error()
                        }
                        cli_core::PromptError::Other(s) => {
                            crate::Error::Prompt(s).to_command_error()
                        }
                    })?;
                if idx == 0 {
                    TargetRepo {
                        repo: c,
                        load_local: true,
                    }
                } else {
                    TargetRepo {
                        repo: n,
                        load_local: false,
                    }
                }
            }
        };

        if !interactive && matches!(mode, cli_core::InteractionMode::Interactive) {
            // unreachable
        }

        let prepare = PrepareSyncInput {
            labels_path: PathBuf::from(".github/labels.yml"),
            named_repo: input.request.repo.clone(),
            target_choice: input.request.target,
            all: input.request.all,
            delete_unmanaged: input.request.delete_unmanaged,
            dry_run: input.request.dry_run,
            yes: input.request.yes,
            force: input.request.force,
            keep: input.request.keep.clone(),
            verbose: input.request.verbose,
        };

        let plan = synchronization::prepare(
            self.workspace.as_ref(),
            self.remote.as_ref(),
            prepare,
            target,
        )
        .map_err(|e| e.to_command_error())?;

        // The sync command prints a preamble in human mode before planning/execution in old behavior.
        // Keep it minimal: verbose/dry-run details are rendered in simulate/apply.
        if ctx.format != OutputFormat::Json {
            writeln!(
                ctx.stderr,
                "syncing {} label(s) from .github/labels.yml to {}",
                plan.selected.len(),
                plan.repo
            )
            .map_err(CommandError::from)?;
        }

        Ok(plan)
    }

    fn simulate(
        &self,
        plan: &Self::Plan,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Simulation> {
        // Render dry-run plan to stderr (human) like before.
        if ctx.format != OutputFormat::Json {
            print_plan(ctx.stderr, plan, true).map_err(|e| e.to_command_error())?;
            if plan.threshold_exceeded {
                let _ = writeln!(
                    ctx.stderr,
                    "warning: deletion threshold would block real deletion without --force: {} planned deletion(s) exceed the limit of {} for {} remote label(s)",
                    plan.deletions.planned.len(),
                    plan.threshold_limit,
                    plan.remote.len()
                );
            }
        }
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
        Ok(SyncSimulation {
            command: "sync",
            repository: plan.repo.clone(),
            dry_run: true,
            selected: plan.selected.len(),
            create: creates,
            update: updates,
            delete: delete_count,
            failed: 0,
        })
    }

    fn apply(&self, plan: Self::Plan, ctx: &mut CommandContext<'_>) -> CommandResult<Self::Output> {
        if plan.verbose && ctx.format != OutputFormat::Json {
            print_plan(ctx.stderr, &plan, false).map_err(|e| e.to_command_error())?;
        }

        let synced = self.remote.sync(&plan.repo, &plan.selected, &plan.remote);
        if ctx.format != OutputFormat::Json {
            report::print_sync_details(ctx.stderr, &synced, plan.verbose)
                .map_err(|e| e.to_command_error())?;
        }

        let deleted = if plan.delete_unmanaged
            && !plan.deletions.planned.is_empty()
            && !synced.systemic_failure()
        {
            let report = self
                .remote
                .delete_planned(&plan.repo, &plan.deletions.planned);
            if ctx.format != OutputFormat::Json {
                report::print_delete_details(ctx.stderr, &report, plan.verbose)
                    .map_err(|e| e.to_command_error())?;
            }
            report
        } else {
            if plan.delete_unmanaged
                && synced.systemic_failure()
                && ctx.format != OutputFormat::Json
            {
                let _ = writeln!(ctx.stdout, "deletion skipped after systemic sync failure");
            }
            DeleteReport::default()
        };

        let created = synchronization::count_actions(&synced, SyncAction::Created);
        let updated = synchronization::count_actions(&synced, SyncAction::Updated);
        let failed = synced.failed.len() + deleted.failed.len();
        let out = SyncOutput {
            command: "sync",
            repository: plan.repo.clone(),
            dry_run: false,
            synced: synced.synced.len(),
            created,
            updated,
            deleted: deleted.deleted.len(),
            failed,
            cancelled: None,
        };

        if failed > 0 {
            let err = Error::LabelOperationsFailed { count: failed };
            let msg = err.to_string();
            let code = err.to_command_error().code().to_string();
            if ctx.format == OutputFormat::Json {
                let doc = serde_json::json!({
                    "status":"failed",
                    "report": out,
                    "error": {"code": code, "message": msg}
                });
                let _ = cli_core::output::write_json_line(ctx.stdout, &doc);
            }
            return Err(CommandError::new(code, msg, 1).with_reported());
        }
        Ok(out)
    }
}

fn print_plan(stderr: &mut dyn Write, plan: &SyncPlan, dry_run: bool) -> Result<(), Error> {
    let view = action::plan::PlanView {
        core: &plan.core,
        local: &plan.local,
        selected: &plan.selected,
        remote: &plan.remote,
        mismatches: &plan.mismatches,
        deletions: &plan.deletions,
        show_deletions: plan.delete_unmanaged,
        dry_run,
    };
    // print_plan expects a generic Write impl; use a small adapter.
    struct W<'a>(&'a mut dyn Write);
    impl<'a> std::io::Write for W<'a> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }
    let mut w = W(stderr);
    action::plan::print_plan(&mut w, view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::synchronization::{SyncRemotePort, SyncWorkspacePort};
    use cli_core::{CommandContext, OutputFormat, PlannedOutcome, Services, run_planned};
    use std::sync::Mutex;

    struct FakeWorkspace {
        labels: String,
        current: Option<String>,
    }
    impl SyncWorkspacePort for FakeWorkspace {
        fn read_labels_file(&self, _path: &std::path::Path) -> Result<String, Error> {
            Ok(self.labels.clone())
        }
        fn current_target_repo(&self) -> Option<String> {
            self.current.clone()
        }
    }

    #[derive(Default)]
    struct FakeRemote {
        remote: Mutex<Vec<String>>,
        synced: Mutex<Vec<String>>,
        deleted: Mutex<Vec<String>>,
        sync_calls: Mutex<usize>,
        delete_calls: Mutex<usize>,
        fail_sync_systemic: bool,
    }
    impl SyncRemotePort for FakeRemote {
        fn list(&self, _repo: &str) -> Result<Vec<String>, Error> {
            Ok(self.remote.lock().unwrap().clone())
        }
        fn sync(&self, _repo: &str, labels: &[Label], _remote: &[String]) -> SyncReport {
            *self.sync_calls.lock().unwrap() += 1;
            let mut report = SyncReport::default();
            if self.fail_sync_systemic {
                report.failed.push(crate::standard::labels::LabelFailure {
                    name: "x".into(),
                    reason: "auth".into(),
                    systemic: true,
                });
                return report;
            }
            for l in labels {
                report.synced.push(crate::standard::labels::SyncedLabel {
                    name: l.name.clone(),
                    action: SyncAction::Created,
                });
                self.synced.lock().unwrap().push(l.name.clone());
            }
            report
        }
        fn delete_planned(&self, _repo: &str, planned: &[String]) -> DeleteReport {
            *self.delete_calls.lock().unwrap() += 1;
            let mut report = DeleteReport {
                planned: planned.to_vec(),
                ..DeleteReport::default()
            };
            for name in planned {
                report.deleted.push(name.clone());
                self.deleted.lock().unwrap().push(name.clone());
            }
            report
        }
    }

    fn labels_yaml() -> String {
        "- name: \"bug\"\n  color: \"d73a4a\"\n  description: \"[Ailura] Bug\"\n".to_string()
    }

    fn make_cmd(remote: Arc<FakeRemote>, current: Option<String>) -> Sync {
        Sync::with_ports(
            Arc::new(FakeWorkspace {
                labels: labels_yaml(),
                current,
            }),
            remote,
        )
    }

    fn run_sync(
        cmd: &Sync,
        args: SyncArgs,
        format: OutputFormat,
    ) -> (
        Result<PlannedOutcome<SyncOutput, SyncSimulation>, CommandError>,
        String,
        String,
    ) {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format,
            verbose: false,
            services: Services::default(),
        };
        let auth = Sync::authorization(&args, &ctx);
        let res = run_planned(cmd, args, &mut ctx, auth, None);
        (
            res,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    fn base_args() -> SyncArgs {
        SyncArgs {
            refs: RefArgs {
                branch: false,
                rev: None,
            },
            request: crate::SyncRequest {
                repo: Some("acme/repo".into()),
                dry_run: false,
                all: false,
                delete_unmanaged: false,
                yes: false,
                force: false,
                keep: vec![],
                non_interactive: false,
                interactive: false,
                target: None,
                verbose: false,
            },
        }
    }

    #[test]
    fn dry_run_does_not_mutate_or_require_confirmation() {
        let remote = Arc::new(FakeRemote {
            remote: Mutex::new(vec!["old".into()]),
            ..Default::default()
        });
        let cmd = make_cmd(remote.clone(), None);
        let mut args = base_args();
        args.request.dry_run = true;
        args.request.delete_unmanaged = true;
        args.request.non_interactive = true;
        let (res, out, _err) = run_sync(&cmd, args, OutputFormat::Json);
        let res = res.expect("dry-run should succeed");
        match res {
            PlannedOutcome::Simulated(sim) => {
                assert!(sim.dry_run);
                assert_eq!(sim.delete, 1);
            }
            _ => panic!("expected simulation"),
        }
        assert_eq!(*remote.sync_calls.lock().unwrap(), 0);
        assert_eq!(*remote.delete_calls.lock().unwrap(), 0);
        let _ = out;
    }

    #[test]
    fn delete_unmanaged_yes_verbose_applies_only_permitted_deletions() {
        let remote = Arc::new(FakeRemote {
            remote: Mutex::new(vec![
                "bug".into(),
                "old".into(),
                "ai".into(),
                "factory/x".into(),
            ]),
            ..Default::default()
        });
        let cmd = make_cmd(remote.clone(), None);
        let mut args = base_args();
        args.request.delete_unmanaged = true;
        args.request.yes = true;
        args.request.verbose = true;
        args.request.non_interactive = true;
        let (res, out, _err) = run_sync(&cmd, args, OutputFormat::Json);
        let res = res.expect("should succeed");
        match res {
            PlannedOutcome::Applied(o) => {
                assert_eq!(o.deleted, 1);
                assert_eq!(o.failed, 0);
            }
            _ => panic!("expected applied"),
        }
        let deleted = remote.deleted.lock().unwrap().clone();
        assert_eq!(deleted, vec!["old".to_string()]);
        assert!(!deleted.contains(&"ai".to_string()));
        assert!(!deleted.contains(&"factory/x".to_string()));
        let _ = out;
    }

    #[test]
    fn force_without_yes_does_not_confirm() {
        let remote = Arc::new(FakeRemote {
            remote: Mutex::new(vec!["old".into()]),
            ..Default::default()
        });
        let cmd = make_cmd(remote.clone(), None);
        let mut args = base_args();
        args.request.delete_unmanaged = true;
        args.request.force = true;
        args.request.yes = false;
        args.request.non_interactive = true;
        let (res, _out, _err) = run_sync(&cmd, args, OutputFormat::Json);
        assert!(
            res.is_err(),
            "force without yes must not bypass confirmation"
        );
        let e = res.unwrap_err();
        assert_eq!(e.code(), "confirmation_required");
        assert_eq!(*remote.delete_calls.lock().unwrap(), 0);
    }

    #[test]
    fn threshold_blocks_without_force_but_force_only_bypasses_threshold() {
        let mut remotes: Vec<String> = (0..20).map(|i| format!("old-{i}")).collect();
        remotes.push("ai".into());
        remotes.push("factory/x".into());
        let remote = Arc::new(FakeRemote {
            remote: Mutex::new(remotes.clone()),
            ..Default::default()
        });
        let cmd = make_cmd(remote.clone(), None);
        let mut args = base_args();
        args.request.delete_unmanaged = true;
        args.request.yes = true;
        args.request.non_interactive = true;
        let (res, _out, _err) = run_sync(&cmd, args, OutputFormat::Json);
        assert!(res.is_err(), "threshold should block");
        assert_eq!(res.unwrap_err().code(), "deletion_threshold_exceeded");
        assert_eq!(*remote.delete_calls.lock().unwrap(), 0);
        let mut args2 = base_args();
        args2.request.delete_unmanaged = true;
        args2.request.yes = true;
        args2.request.non_interactive = true;
        args2.request.force = true;
        let (res2, _out, _err) = run_sync(&cmd, args2, OutputFormat::Json);
        assert!(res2.is_ok(), "force should bypass threshold");
        let deleted = remote.deleted.lock().unwrap().clone();
        assert!(deleted.contains(&"old-0".to_string()));
        assert!(!deleted.contains(&"ai".to_string()));
        assert!(!deleted.contains(&"factory/x".to_string()));
    }

    #[test]
    fn mismatch_requires_target_non_interactive() {
        let remote = Arc::new(FakeRemote::default());
        let cmd = make_cmd(remote, Some("acme/current".into()));
        let mut args = base_args();
        args.request.repo = Some("acme/named".into());
        args.request.non_interactive = true;
        let (res, _out, _err) = run_sync(&cmd, args, OutputFormat::Json);
        assert!(res.is_err());
        let msg = res.unwrap_err().message_text().to_string();
        assert!(
            msg.contains("--target") || msg.contains("differs"),
            "msg:{msg}"
        );
    }

    #[test]
    fn no_delete_after_systemic_sync_failure() {
        let remote = Arc::new(FakeRemote {
            remote: Mutex::new(vec!["old".into()]),
            fail_sync_systemic: true,
            ..Default::default()
        });
        let cmd = make_cmd(remote.clone(), None);
        let mut args = base_args();
        args.request.delete_unmanaged = true;
        args.request.yes = true;
        args.request.non_interactive = true;
        let (res, _out, _err) = run_sync(&cmd, args, OutputFormat::Json);
        assert!(res.is_err());
        assert_eq!(
            *remote.delete_calls.lock().unwrap(),
            0,
            "must not delete after systemic sync failure"
        );
    }

    #[test]
    fn aliases_are_declared() {
        let md = Sync::metadata();
        assert!(md.aliases.contains(&"sy"));
    }
}
