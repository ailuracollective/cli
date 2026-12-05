use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use ailura_core::{Registry, run_with_registry};
use standards::Error;
use standards::application::inspection::SnapshotSource;
use standards::application::sources::{
    DownloadOutput, LocalVersion, LocalVersionsOutput, RemoteVersion, RemoteVersionsOutput,
    VersionSources,
};
use standards::{Snapshot, Source};

#[derive(Clone)]
struct FakeSnapshotSource {
    root: PathBuf,
}
impl SnapshotSource for FakeSnapshotSource {
    fn snapshot(&self, _repo: &str, _source: &Source) -> Result<Snapshot, Error> {
        Ok(Snapshot::new("acme/std@v1.2.3", self.root.clone()))
    }
}

#[derive(Clone)]
struct FakeVersions;
impl VersionSources for FakeVersions {
    fn list_local(&self, repo: &str) -> Result<LocalVersionsOutput, Error> {
        Ok(LocalVersionsOutput {
            repository: repo.to_string(),
            root: "/tmp/store".to_string(),
            versions: vec![LocalVersion {
                version: "v1.0.0".into(),
                commit: Some("abc".into()),
            }],
        })
    }
    fn list_remote(&self, repo: &str) -> Result<RemoteVersionsOutput, Error> {
        Ok(RemoteVersionsOutput {
            repository: repo.to_string(),
            versions: vec![RemoteVersion {
                number: 1,
                version: "v1.0.0".into(),
                downloaded: true,
            }],
        })
    }
    fn download(
        &self,
        _repo: &str,
        requested: &str,
        refresh: bool,
    ) -> Result<DownloadOutput, Error> {
        Ok(DownloadOutput {
            version: requested.to_string(),
            path: "/tmp/v1".into(),
            commit: "abc".into(),
            downloaded: refresh,
        })
    }
}

fn setup() -> (PathBuf, Registry) {
    let root = std::env::temp_dir().join(format!("ailura-reg-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".github")).unwrap();
    fs::write(root.join(".github/labels.yml"), "labels: []\n").unwrap();
    let mut reg = Registry::new("ailura", "0.1.0", "test");
    standards::register_with(
        &mut reg,
        FakeSnapshotSource { root: root.clone() },
        FakeVersions,
    )
    .unwrap();
    (root, reg)
}

fn run(reg: &Registry, args: &[&str]) -> (ExitCode, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_with_registry(reg, args.iter().copied(), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn registry_lists_and_shows_via_actual_commands() {
    let (_root, reg) = setup();
    let (code, out, err) = run(&reg, &["ailura", "standards", "list", "-o", "json"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["repository"], "acme/std");
    assert!(out.contains("labels.yml"));

    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "show",
            ".github/labels.yml",
            "-o",
            "raw",
        ],
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "{err}");
    assert_eq!(out, "labels: []\n");

    let (code, out, err) = run(&reg, &["ailura", "s", "ls", "-o", "json"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(err.is_empty(), "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["revision"], "v1.2.3");
}

#[test]
fn registry_versions_local_remote_download() {
    let (_root, reg) = setup();
    let (code, out, _err) = run(&reg, &["ailura", "standards", "versions", "-o", "json"]);
    assert_eq!(code, ExitCode::SUCCESS);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["versions"][0]["version"], "v1.0.0");

    let (code, out, _err) = run(
        &reg,
        &["ailura", "standards", "versions", "--remote", "-o", "json"],
    );
    assert_eq!(code, ExitCode::SUCCESS);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["versions"][0]["number"], 1);

    let (code, out, _err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "versions",
            "--download",
            "1",
            "--refresh",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, ExitCode::SUCCESS);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["downloaded"], true);
}
