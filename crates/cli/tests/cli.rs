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
fn version_command_prints_application_identity() {
    let (code, out, err) = run(&["ailura", "version"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(out, format!("ailura {}\n", env!("CARGO_PKG_VERSION")));
    assert!(err.is_empty(), "unexpected stderr: {err}");
}

#[test]
fn version_alias_v_works() {
    let (code, out, err) = run(&["ailura", "v"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(out, format!("ailura {}\n", env!("CARGO_PKG_VERSION")));
    assert!(err.is_empty(), "unexpected stderr: {err}");
}

#[test]
fn version_json_outputs_single_document() {
    let (code, out, err) = run(&["ailura", "v", "-o", "json"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "stderr: {err}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["name"], "ailura");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(out.matches('\n').count(), 1);
}

#[test]
fn help_lists_version_not_greet() {
    let (code, out, err) = run(&["ailura", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(out.contains("version"), "stdout: {out}");
    assert!(!out.contains("greet"), "greet must be removed: {out}");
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
