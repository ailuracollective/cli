use std::process::ExitCode;

use ailura_core::run_with;

struct Output {
    code: ExitCode,
    stdout: String,
    stderr: String,
}

fn run(args: &[&str]) -> Output {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with(args.iter().copied(), &mut stdout, &mut stderr);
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
