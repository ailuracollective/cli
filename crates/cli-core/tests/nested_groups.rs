use std::io::{self, Write};
use std::process::ExitCode;

use clap::Args;
use cli_core::command::{Command, CommandContext, CommandMetadata, CommandResult};
use cli_core::output::{OutputFormat, RenderOutput};
use cli_core::{Group, RegistrationError, Registry, run_with_registry};
use serde::Serialize;

struct Run;
#[derive(Debug, Args)]
struct RunInput {
    #[arg(long)]
    name: String,
}

#[derive(Debug, Serialize)]
struct RunOutput {
    name: String,
}

impl RenderOutput for RunOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "run:{}", self.name)
    }
}

impl Command for Run {
    type Input = RunInput;
    type Output = RunOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("run", "Run the daemon.")
    }

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json]
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(RunOutput { name: input.name })
    }
}

struct Status;
#[derive(Debug, Args)]
struct StatusInput;

#[derive(Debug, Serialize)]
struct StatusOutput {
    ok: bool,
}

impl RenderOutput for StatusOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "ok={}", self.ok)
    }
}

impl Command for Status {
    type Input = StatusInput;
    type Output = StatusOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("status", "Show daemon status.").with_aliases(&["st"])
    }

    fn execute(
        &self,
        _input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(StatusOutput { ok: true })
    }
}

struct RootStatus;
#[derive(Debug, Args)]
struct RootStatusInput;

#[derive(Debug, Serialize)]
struct RootStatusOutput {
    root: bool,
}

impl RenderOutput for RootStatusOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "root={}", self.root)
    }
}

impl Command for RootStatus {
    type Input = RootStatusInput;
    type Output = RootStatusOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("status", "Show root status.")
    }

    fn execute(
        &self,
        _input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(RootStatusOutput { root: true })
    }
}

fn nested_registry() -> Registry {
    let mut daemon = Group::new("daemon", "Daemon operations.").with_aliases(&["d"]);
    daemon.register(Run).unwrap();
    daemon.register(Status).unwrap();

    let mut factory = Group::new("factory", "Factory operations.");
    factory.register_group(daemon).unwrap();

    let mut reg = Registry::new("app", "0.1.0", "Test app.");
    reg.register_group(factory).unwrap();
    reg
}

struct Output {
    code: ExitCode,
    stdout: String,
    stderr: String,
}

fn run_with(reg: &Registry, args: &[&str]) -> Output {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with_registry(reg, args.iter().copied(), &mut stdout, &mut stderr);
    Output {
        code,
        stdout: String::from_utf8(stdout).expect("stdout utf-8"),
        stderr: String::from_utf8(stderr).expect("stderr utf-8"),
    }
}

#[test]
fn dispatches_nested_leaf() {
    let reg = nested_registry();
    let out = run_with(
        &reg,
        &["app", "factory", "daemon", "run", "--name", "worker"],
    );
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert_eq!(out.stdout, "run:worker\n");
    assert_eq!(out.stderr, "");
}

#[test]
fn dispatches_nested_leaf_through_aliases() {
    let reg = nested_registry();
    let out = run_with(&reg, &["app", "factory", "d", "st"]);
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert_eq!(out.stdout, "ok=true\n");
    assert_eq!(out.stderr, "");
}

#[test]
fn group_help_pages_resolve() {
    let reg = nested_registry();

    let factory = run_with(&reg, &["app", "factory", "--help"]);
    assert_eq!(factory.code, ExitCode::SUCCESS);
    assert!(factory.stdout.contains("Factory operations."));
    assert!(factory.stdout.contains("daemon"));

    let daemon = run_with(&reg, &["app", "factory", "daemon", "--help"]);
    assert_eq!(daemon.code, ExitCode::SUCCESS);
    assert!(daemon.stdout.contains("Daemon operations."));
    assert!(daemon.stdout.contains("run"));
    assert!(daemon.stdout.contains("status"));
}

#[test]
fn leaf_help_resolves() {
    let reg = nested_registry();
    let out = run_with(&reg, &["app", "factory", "daemon", "run", "--help"]);
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert!(out.stdout.contains("Run the daemon."));
    assert!(out.stdout.contains("--name"));
}

#[test]
fn selected_leaf_governs_supported_output_formats() {
    let reg = nested_registry();

    let json = run_with(
        &reg,
        &[
            "app", "factory", "daemon", "run", "--name", "worker", "-o", "json",
        ],
    );
    assert_eq!(json.code, ExitCode::SUCCESS);
    assert_eq!(json.stderr, "");
    let value: serde_json::Value = serde_json::from_str(&json.stdout).expect("json");
    assert_eq!(value["name"], "worker");

    let raw = run_with(
        &reg,
        &[
            "app", "factory", "daemon", "run", "--name", "worker", "-o", "raw",
        ],
    );
    assert_eq!(raw.code, ExitCode::from(2));
    assert_eq!(raw.stdout, "");
    assert!(raw.stderr.contains("output format 'raw' is not supported"));
}

#[test]
fn json_usage_error_is_structured_for_nested_unknown_command() {
    let reg = nested_registry();
    let out = run_with(&reg, &["app", "factory", "daemon", "bogus", "-o", "json"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert_eq!(out.stderr, "");
    let err: serde_json::Value = serde_json::from_str(&out.stdout).expect("json error");
    assert_eq!(err["error"]["code"], "invalid_usage");
}

#[test]
fn sibling_conflict_between_command_and_group_is_rejected() {
    let mut group = Group::new("factory", "Factory operations.");
    group.register(RootStatus).unwrap();
    let subgroup = Group::new("status", "Status group.");
    let err = match group.register_group(subgroup) {
        Ok(_) => panic!("expected conflict"),
        Err(err) => err,
    };
    assert!(matches!(
        err,
        RegistrationError::DuplicateName { .. } | RegistrationError::NameConflictsWithAlias { .. }
    ));
}

#[test]
fn alias_conflict_between_group_and_command_is_rejected() {
    let mut group = Group::new("factory", "Factory operations.");
    group.register(Status).unwrap(); // status alias st
    let subgroup = Group::new("other", "Other group.").with_aliases(&["st"]);
    let err = match group.register_group(subgroup) {
        Ok(_) => panic!("expected conflict"),
        Err(err) => err,
    };
    assert!(matches!(
        err,
        RegistrationError::DuplicateAlias { .. } | RegistrationError::NameConflictsWithAlias { .. }
    ));
}

#[test]
fn names_in_unrelated_branches_remain_independent() {
    let mut daemon = Group::new("daemon", "Daemon operations.");
    daemon.register(Status).unwrap();

    let mut other = Group::new("other", "Other operations.");
    other.register(Status).unwrap(); // same name, different branch

    let mut factory = Group::new("factory", "Factory operations.");
    factory.register_group(daemon).unwrap();
    factory.register_group(other).unwrap();

    let mut reg = Registry::new("app", "0.1.0", "Test app.");
    reg.register_group(factory).unwrap();

    let daemon_out = run_with(&reg, &["app", "factory", "daemon", "status"]);
    assert_eq!(daemon_out.code, ExitCode::SUCCESS);
    assert_eq!(daemon_out.stdout, "ok=true\n");

    let other_out = run_with(&reg, &["app", "factory", "other", "status"]);
    assert_eq!(other_out.code, ExitCode::SUCCESS);
    assert_eq!(other_out.stdout, "ok=true\n");
}
