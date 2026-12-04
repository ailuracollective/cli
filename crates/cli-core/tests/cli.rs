use std::io::{self, Write};
use std::process::ExitCode;

use cli_core::command::{Command, CommandContext, CommandMetadata, CommandResult};
use cli_core::output::RenderOutput;
use cli_core::{Registry, run_with_registry};
use serde::Serialize;

struct Greet;
#[derive(Debug, clap::Args)]
struct GreetInput {
    #[arg(short, long, default_value = "world")]
    name: String,
}
#[derive(Debug, Clone, Serialize)]
struct GreetOutput {
    message: String,
}
impl RenderOutput for GreetOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "{}", self.message)
    }
}
impl Command for Greet {
    type Input = GreetInput;
    type Output = GreetOutput;
    fn metadata() -> CommandMetadata {
        CommandMetadata::new("greet", "Print a greeting.")
    }
    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(GreetOutput {
            message: format!("Hello, {}!", input.name),
        })
    }
}

fn registry() -> Registry {
    let mut r = Registry::new("ailura", "0.1.0", "Ailura command line interface.");
    r.register(Greet).unwrap();
    r
}

struct Output {
    code: ExitCode,
    stdout: String,
    stderr: String,
}

fn run(args: &[&str]) -> Output {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let reg = registry();
    let code = run_with_registry(&reg, args.iter().copied(), &mut stdout, &mut stderr);
    Output {
        code,
        stdout: String::from_utf8(stdout).expect("stdout is utf-8"),
        stderr: String::from_utf8(stderr).expect("stderr is utf-8"),
    }
}

#[test]
fn greet_defaults_to_world() {
    let out = run(&["ailura", "greet"]);
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert_eq!(out.stdout, "Hello, world!\n");
    assert_eq!(out.stderr, "");
}

#[test]
fn greet_accepts_long_and_short_name() {
    let long = run(&["ailura", "greet", "--name", "Ailura"]);
    assert_eq!(long.code, ExitCode::SUCCESS);
    assert_eq!(long.stdout, "Hello, Ailura!\n");

    let short = run(&["ailura", "greet", "-n", "Ailura"]);
    assert_eq!(short.code, ExitCode::SUCCESS);
    assert_eq!(short.stdout, "Hello, Ailura!\n");
}

#[test]
fn greet_rejects_missing_flag_value() {
    let out = run(&["ailura", "greet", "--name"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert!(out.stderr.contains("--name"), "stderr: {}", out.stderr);
    assert_eq!(out.stdout, "");
}

#[test]
fn help_goes_to_stdout_and_succeeds() {
    let out = run(&["ailura", "--help"]);
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert!(
        out.stdout.contains("Usage: ailura"),
        "stdout: {}",
        out.stdout
    );
    assert!(out.stdout.contains("greet"), "stdout: {}", out.stdout);
}

#[test]
fn version_goes_to_stdout_and_succeeds() {
    let out = run(&["ailura", "--version"]);
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert!(
        out.stdout.starts_with("ailura 0.1.0"),
        "stdout: {}",
        out.stdout
    );
}

#[test]
fn help_and_version_end_with_exactly_one_newline() {
    for args in [["ailura", "--help"], ["ailura", "--version"]] {
        let out = run(&args);
        assert_eq!(out.code, ExitCode::SUCCESS);
        assert!(out.stdout.ends_with('\n'), "missing trailing newline");
        assert!(
            !out.stdout.ends_with("\n\n"),
            "trailing blank line in: {:?}",
            out.stdout
        );
    }
}

#[test]
fn unknown_subcommand_fails_with_usage() {
    let out = run(&["ailura", "bogus"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert!(
        out.stderr.contains("unrecognized subcommand"),
        "stderr: {}",
        out.stderr
    );
    assert_eq!(out.stdout, "");
}

#[test]
fn standards_group_is_not_registered_by_core_runtime() {
    let out = run(&["ailura", "standards", "list"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert!(
        out.stderr.contains("unrecognized subcommand"),
        "stderr: {}",
        out.stderr
    );

    let top = run(&["ailura", "--help"]);
    assert!(
        !top.stdout.contains("standards"),
        "core must not register standards: {}",
        top.stdout
    );
}

#[test]
fn greet_json_outputs_single_document() {
    let out = run(&["ailura", "greet", "-o", "json", "--name", "Ailura"]);
    assert_eq!(out.code, ExitCode::SUCCESS);
    assert_eq!(out.stderr, "");
    let value: serde_json::Value = serde_json::from_str(&out.stdout).expect("json");
    assert_eq!(value["message"], "Hello, Ailura!");
    assert_eq!(out.stdout.matches('\n').count(), 1);
}

#[test]
fn invalid_output_format_is_usage_error() {
    let out = run(&["ailura", "greet", "-o", "yaml"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.contains("invalid value"),
        "stderr: {}",
        out.stderr
    );
}

#[test]
fn unknown_subcommand_json_error_is_single_document() {
    let out = run(&["ailura", "-o", "json", "bogus"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert_eq!(out.stderr, "");
    let value: serde_json::Value = serde_json::from_str(&out.stdout).expect("json");
    assert_eq!(value["error"]["code"], "invalid_usage");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unrecognized subcommand")
    );
}

#[test]
fn unsupported_format_for_command_is_invalid_usage() {
    let out = run(&["ailura", "greet", "-o", "raw"]);
    assert_eq!(out.code, ExitCode::from(2));
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.contains("not supported"),
        "stderr: {}",
        out.stderr
    );
}
