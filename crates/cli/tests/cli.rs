use std::process::ExitCode;

fn run(args: &[&str]) -> (ExitCode, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run_with(args.iter().copied(), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).expect("stdout utf8"),
        String::from_utf8(err).expect("stderr utf8"),
    )
}

#[test]
fn version_command_json() {
    let (code, out, err) = run(&["ailura", "v", "-o", "json"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["name"], "ailura");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn version_command_human() {
    let (code, out, err) = run(&["ailura", "version"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(out, format!("ailura {}\n", env!("CARGO_PKG_VERSION")));
    assert!(err.is_empty(), "unexpected stderr: {err}");
}

#[test]
fn greet_is_unknown_command() {
    let (code, _out, err) = run(&["ailura", "greet"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(
        err.contains("unrecognized subcommand") || err.contains("unknown"),
        "stderr: {err}"
    );
}

#[test]
fn help_lists_version_not_greet() {
    let (code, out, err) = run(&["ailura", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(out.contains("version"));
    assert!(!out.contains("greet"), "greet must be removed: {out}");
}

#[test]
fn root_version_flag_uses_compiled_metadata() {
    let (code, out, err) = run(&["ailura", "--version"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert_eq!(out.trim(), format!("ailura {}", env!("CARGO_PKG_VERSION")));
}

#[cfg(feature = "standards")]
#[test]
fn standards_group_is_mounted_when_feature_is_on() {
    let (code, out, err) = run(&["ailura", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(
        out.contains("standards"),
        "top-level help should advertise standards: {out}"
    );

    let (code, out, err) = run(&["ailura", "standards", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(out.contains("list"), "stdout: {out}");
    assert!(out.contains("show"), "stdout: {out}");
}

#[test]
fn invalid_output_format_is_rejected() {
    let (code, out, err) = run(&["ailura", "version", "-o", "nope"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(out.is_empty(), "stdout: {out}");
    assert!(err.contains("invalid value"), "stderr: {err}");
}

#[test]
fn json_error_on_unknown_command() {
    let (code, out, err) = run(&["ailura", "-o", "json", "nope"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(err.is_empty(), "stderr: {err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["error"]["code"], "invalid_usage");
}

#[cfg(feature = "standards")]
#[test]
fn standards_raw_is_rejected_for_non_show() {
    let (code, out, err) = run(&["ailura", "standards", "list", "-o", "raw"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(out.is_empty(), "stdout: {out}");
    assert!(err.contains("not supported"), "stderr: {err}");
}

#[cfg(feature = "standards")]
#[test]
fn standards_json_error_on_unknown_subcommand() {
    let (code, out, err) = run(&["ailura", "standards", "-o", "json", "bogus"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(err.is_empty(), "stderr: {err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["error"]["code"], "invalid_usage");
}

#[cfg(feature = "standards")]
#[test]
fn standards_alias_s_and_command_aliases_are_advertised() {
    let (code, out, err) = run(&["ailura", "s", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(out.contains("list"), "stdout: {out}");
    assert!(out.contains("ls"), "stdout: {out}");
    assert!(out.contains("show"), "stdout: {out}");
    assert!(out.contains("sh"), "stdout: {out}");
    assert!(out.contains("versions"), "stdout: {out}");
}

#[cfg(feature = "standards")]
#[test]
fn standards_versions_alias_v_is_advertised() {
    let (code, out, err) = run(&["ailura", "standards", "v", "--help"]);
    // --help on versions subcommand should succeed
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(out.contains("--remote"), "stdout: {out}");
    assert!(out.contains("--download"), "stdout: {out}");
    assert!(out.contains("--refresh"), "stdout: {out}");
}

#[cfg(feature = "standards")]
#[test]
fn standards_scope_flags_are_accepted() {
    // Parsing/validation should accept -r/-b/--rv aliases at group scope.
    // We use --help to avoid network access.
    let (code, out, err) = run(&["ailura", "s", "-r", "acme/std", "ls", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS, "stderr: {err}");
    assert!(
        out.contains("list") || out.contains("List") || out.contains("Usage"),
        "stdout: {out}"
    );
}

#[test]
fn both_binaries_share_same_entry_behavior() {
    // both binaries call cli::run() -> same registry/output
    let (code1, out1, err1) = run(&["alu", "v", "-o", "json"]);
    let (code2, out2, err2) = run(&["ailura", "v", "-o", "json"]);
    assert_eq!(code1, code2);
    assert_eq!(out1, out2);
    assert_eq!(err1, err2);
}

#[cfg(feature = "standards")]
#[test]
fn standards_branch_and_rev_conflict() {
    let (code, out, err) = run(&["ailura", "s", "--branch", "--rev", "v1.0.0", "ls"]);
    assert_eq!(code, ExitCode::from(2));
    assert!(out.is_empty(), "stdout: {out}");
    assert!(
        err.contains("cannot be used with") || err.to_lowercase().contains("conflict"),
        "stderr: {err}"
    );
}

fn run_binary(binary: &str, args: &[&str]) -> std::process::Output {
    std::process::Command::new(binary)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("execute compiled binary")
}

const BINARIES: [&str; 2] = [env!("CARGO_BIN_EXE_ailura"), env!("CARGO_BIN_EXE_alu")];

#[test]
fn both_installed_entry_points_agree_on_output_streams_and_exit_codes() {
    for args in [
        &["v", "-o", "json"][..],
        &["v", "-o", "human"][..],
        &["greet", "-o", "json"][..],
        &["no-such-command"][..],
        &["--help"][..],
    ] {
        let [left, right] = BINARIES.map(|binary| run_binary(binary, args));
        assert_eq!(left.status, right.status, "{args:?}");
        let canonicalize = |bytes: &[u8]| {
            String::from_utf8(bytes.to_vec())
                .unwrap()
                .replace("Usage: alu ", "Usage: ailura ")
        };
        assert_eq!(
            canonicalize(&left.stdout),
            canonicalize(&right.stdout),
            "{args:?}"
        );
        assert_eq!(
            canonicalize(&left.stderr),
            canonicalize(&right.stderr),
            "{args:?}"
        );
    }

    for binary in BINARIES {
        let version = run_binary(binary, &["v", "-o", "json"]);
        assert_eq!(version.status.code(), Some(0));
        assert!(version.stderr.is_empty());
        let value: serde_json::Value = serde_json::from_slice(&version.stdout).unwrap();
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        let removed = run_binary(binary, &["greet", "-o", "json"]);
        assert_eq!(removed.status.code(), Some(2));
        assert!(removed.stderr.is_empty());
        let error: serde_json::Value = serde_json::from_slice(&removed.stdout).unwrap();
        assert_eq!(error["error"]["code"], "invalid_usage");
    }
}

#[test]
fn both_processes_match_the_standards_feature_and_non_tty_contract() {
    for binary in BINARIES {
        let group = run_binary(binary, &["standards", "--help"]);
        assert_eq!(group.status.success(), cfg!(feature = "standards"));
        if cfg!(feature = "standards") {
            for (command, alias) in [
                ("list", "ls"),
                ("show", "sh"),
                ("versions", "v"),
                ("init", "i"),
                ("update", "u"),
                ("lock", "l"),
                ("sync", "sy"),
            ] {
                let canonical = run_binary(binary, &["standards", command, "--help"]);
                let alias = run_binary(binary, &["s", alias, "--help"]);
                assert_eq!(canonical.status.code(), Some(0), "{command}");
                assert_eq!(canonical.stdout, alias.stdout, "{command}");
                assert!(
                    canonical.stderr.is_empty() && alias.stderr.is_empty(),
                    "{command}"
                );
            }
            let explicit = run_binary(
                binary,
                &["standards", "init", "--interactive", "-o", "json"],
            );
            assert_eq!(explicit.status.code(), Some(2));
            assert!(explicit.stderr.is_empty());
            let error: serde_json::Value = serde_json::from_slice(&explicit.stdout).unwrap();
            assert_eq!(error["error"]["code"], "invalid_usage");
            assert!(
                error["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("terminal")
            );
        }
    }
}

#[cfg(feature = "standards")]
#[test]
fn documentation_examples_run_as_written_against_both_binaries() {
    let guide = include_str!("../docs/conformance.md");
    let examples = guide
        .split_once("```cli-smoke\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    for example in examples.lines() {
        let mut words = example.split_ascii_whitespace();
        let command = words.next().expect("documented shell command");
        assert_eq!(command, "alu");
        let args: Vec<_> = words.collect();
        for binary in BINARIES {
            let output = run_binary(binary, &args);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{example}: {:?}",
                output.stderr
            );
            assert!(output.stderr.is_empty(), "{example}: {:?}", output.stderr);
        }
    }
}
