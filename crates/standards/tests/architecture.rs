//! Architecture guard for the workspace and production Rust source graph (#13).

#[path = "architecture/graph.rs"]
mod graph;
#[path = "architecture/source.rs"]
mod source;

use std::path::Path;
use std::process::Command;

#[test]
fn cargo_workspace_has_only_the_intended_edges() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata = serde_json::from_slice(&output.stdout).expect("parse cargo metadata");
    let failures = graph::validate(&metadata);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn production_rust_respects_module_and_effect_boundaries() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let failures = source::validate(&root).expect("read and parse workspace sources");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
