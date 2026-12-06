#![cfg(feature = "standards")]

use std::process::Command;

#[test]
fn pr_checks_parses_with_inherited_source_flags() {
    for binary in [env!("CARGO_BIN_EXE_ailura"), env!("CARGO_BIN_EXE_alu")] {
        let out = Command::new(binary)
            .args(["standards", "pr-checks", "--help"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(help.contains("--target-repo"));
        assert!(help.contains("--repo"));
    }
}
