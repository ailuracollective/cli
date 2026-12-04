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
fn greet_is_registered() {
    let (code, out, err) = run(&["ailura", "greet", "--name", "Ailura"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(out, "Hello, Ailura!\n");
    assert!(err.is_empty(), "unexpected stderr: {err}");
}

#[test]
fn help_lists_greet() {
    let (code, out, err) = run(&["ailura", "--help"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "unexpected stderr: {err}");
    assert!(out.contains("greet"));
    assert!(out.contains("Print a greeting."));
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
