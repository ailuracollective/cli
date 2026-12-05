use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cli_core::Registry;
use standards::application::ports::{
    CacheStore, SourceError, SourceProvider, SourceResult, SourcesGateway,
};
use standards::infrastructure::cache::Store;
use standards::register_with_gateway;

struct FakeProvider {
    repo: String,
    versions: Vec<String>,
    commits: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
    fetches: AtomicUsize,
}
impl FakeProvider {
    fn new(repo: &str, versions: Vec<&str>) -> Self {
        let mut commits = std::collections::BTreeMap::new();
        for (i, v) in versions.iter().enumerate() {
            commits.insert(v.to_string(), format!("{:040x}", i + 1));
        }
        Self {
            repo: repo.to_string(),
            versions: versions.iter().map(|s| s.to_string()).collect(),
            commits: std::sync::Mutex::new(commits),
            fetches: AtomicUsize::new(0),
        }
    }
}
impl SourceProvider for FakeProvider {
    fn latest_release(&self) -> SourceResult<String> {
        self.versions
            .last()
            .cloned()
            .ok_or_else(|| SourceError::NoRelease {
                repo: self.repo.clone(),
            })
    }
    fn versions(&self) -> SourceResult<Vec<String>> {
        Ok(self.versions.clone())
    }
    fn resolve_commit(&self, reference: &str) -> SourceResult<String> {
        let commits = self.commits.lock().unwrap();
        commits
            .get(reference)
            .cloned()
            .ok_or_else(|| SourceError::NoSuchVersion {
                repo: self.repo.clone(),
                reference: reference.to_string(),
            })
    }
    fn fetch(&self, reference: &str) -> SourceResult<Vec<u8>> {
        self.fetches.fetch_add(1, Ordering::Relaxed);
        // build tarball with standard files
        let mut bytes = Vec::new();
        {
            let enc = flate2::write::GzEncoder::new(&mut bytes, flate2::Compression::none());
            let mut b = tar::Builder::new(enc);
            let mut add = |name: &str, content: &[u8]| {
                let mut h = tar::Header::new_gnu();
                h.set_size(content.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append_data(&mut h, format!("root/{name}"), content)
                    .unwrap();
            };
            add(".github/labels.yml", b"- name: bug\n  color: ff0000\n");
            add(".github/ISSUE_TEMPLATE/bug.yml", b"name: Bug\n");
            add("CODEOWNERS", b"* @acme\n");
            let enc = b.into_inner().unwrap();
            enc.finish().unwrap();
        }
        let _ = reference;
        Ok(bytes)
    }
}

struct FakeGateway {
    provider: Arc<FakeProvider>,
    store: Store,
}
impl SourcesGateway for FakeGateway {
    fn snapshot_reader(
        &self,
        handle: &standards::application::ports::SnapshotLocation,
    ) -> Box<dyn standards::application::ports::SnapshotReader> {
        Box::new(standards::infrastructure::cache::Snapshot::new(
            handle.origin(),
            handle.root().to_path_buf(),
        ))
    }

    fn source_provider(&self, _repo: &str) -> SourceResult<Box<dyn SourceProvider>> {
        Ok(Box::new(ProviderClone(self.provider.clone())))
    }
    fn cache_store(&self) -> SourceResult<Box<dyn CacheStore>> {
        Ok(Box::new(self.store.clone()))
    }
}
struct ProviderClone(Arc<FakeProvider>);
impl SourceProvider for ProviderClone {
    fn latest_release(&self) -> SourceResult<String> {
        self.0.latest_release()
    }
    fn versions(&self) -> SourceResult<Vec<String>> {
        self.0.versions()
    }
    fn resolve_commit(&self, reference: &str) -> SourceResult<String> {
        self.0.resolve_commit(reference)
    }
    fn fetch(&self, reference: &str) -> SourceResult<Vec<u8>> {
        self.0.fetch(reference)
    }
}

fn tempdir(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ailura-reg-test-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn registry_with(gw: Arc<dyn SourcesGateway>) -> Registry {
    let mut reg = Registry::new("ailura", "0.0.0-test", "test");
    register_with_gateway(&mut reg, gw).unwrap();
    reg
}

fn run(reg: &Registry, args: &[&str]) -> (std::process::ExitCode, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli_core::run_with_registry(reg, args.iter().copied(), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn registry_invokes_list_show_versions_commands() {
    let dir = tempdir("listshow");
    let provider = Arc::new(FakeProvider::new("acme/std", vec!["v1.0.0", "v1.1.0"]));
    let gw = Arc::new(FakeGateway {
        provider: provider.clone(),
        store: Store::at(dir.clone()),
    });
    let reg = registry_with(gw);

    // list json
    let (code, out, err) = run(
        &reg,
        &["ailura", "standards", "-r", "acme/std", "ls", "-o", "json"],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err} out:{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["repository"], "acme/std");
    assert!(out.contains(".github/labels.yml"));

    // show raw byte preservation
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "show",
            "CODEOWNERS",
            "-o",
            "raw",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    assert_eq!(out, "* @acme\n");

    // show json
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "show",
            ".github/labels.yml",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["kind"], "file");
    assert_eq!(v["content"], "- name: bug\n  color: ff0000\n");

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn registry_versions_local_remote_download_refresh_with_fakes() {
    let dir = tempdir("versions");
    let provider = Arc::new(FakeProvider::new("acme/std", vec!["v1.0.0", "v1.1.0"]));
    let gw = Arc::new(FakeGateway {
        provider: provider.clone(),
        store: Store::at(dir.clone()),
    });
    let reg = registry_with(gw);

    // remote listing
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "versions",
            "--remote",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["versions"][0]["version"], "v1.0.0");
    assert_eq!(v["versions"][1]["version"], "v1.1.0");
    assert_eq!(v["versions"][0]["downloaded"], false);

    // download
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "versions",
            "--download",
            "1",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["version"], "v1.0.0");
    assert_eq!(v["downloaded"], true);

    // local offline listing (no provider needed after download, but our fake is fine)
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "versions",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["repository"], "acme/std");
    assert!(
        v["versions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["version"] == "v1.0.0")
    );

    // refresh download
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "versions",
            "--download",
            "v1.0.0",
            "--refresh",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["version"], "v1.0.0");

    // downloaded flag reflects in remote listing
    let (code, out, err) = run(
        &reg,
        &[
            "ailura",
            "standards",
            "-r",
            "acme/std",
            "versions",
            "--remote",
            "-o",
            "json",
        ],
    );
    assert_eq!(code, std::process::ExitCode::SUCCESS, "err:{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["versions"][0]["downloaded"], true);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn registry_rejects_raw_for_list() {
    let dir = tempdir("raw");
    let provider = Arc::new(FakeProvider::new("acme/std", vec!["v1.0.0"]));
    let gw = Arc::new(FakeGateway {
        provider,
        store: Store::at(dir.clone()),
    });
    let reg = registry_with(gw);
    let (code, _out, err) = run(&reg, &["ailura", "standards", "list", "-o", "raw"]);
    assert_eq!(code, std::process::ExitCode::from(2));
    assert!(
        err.contains("not supported") || err.contains("invalid"),
        "err:{err}"
    );
    let _ = fs::remove_dir_all(dir);
}

fn registered_commands() -> cli_core::Registry {
    let mut registry = cli_core::Registry::new("test", "0.0.0", "Registry tests");
    standards::register(&mut registry).unwrap();
    registry
}

#[test]
fn real_registry_lists_all_seven_standards_commands_and_their_aliases() {
    let registry = registered_commands();
    for (name, alias) in [
        ("list", "ls"),
        ("show", "sh"),
        ("versions", "v"),
        ("init", "i"),
        ("update", "u"),
        ("lock", "l"),
        ("sync", "sy"),
    ] {
        let parsed = registry
            .clap_command()
            .try_get_matches_from(["test", "s", alias, "--help"])
            .unwrap_err();
        assert_eq!(
            parsed.kind(),
            clap::error::ErrorKind::DisplayHelp,
            "{name}: {parsed}"
        );
    }
}

#[test]
fn registered_sync_schema_preserves_explicit_deletion_and_scripted_options() {
    let registry = registered_commands();
    let plain = registry
        .clap_command()
        .try_get_matches_from(["test", "standards", "sync"])
        .unwrap();
    let sync = plain
        .subcommand_matches("standards")
        .unwrap()
        .subcommand_matches("sync")
        .unwrap();
    assert!(!sync.get_flag("delete_unmanaged"));

    let scripted = registry
        .clap_command()
        .try_get_matches_from([
            "test",
            "standards",
            "sync",
            "acme/named",
            "--delete-unmanaged",
            "--yes",
            "--force",
            "--keep",
            "meta/",
            "--keep",
            "old-*",
            "--ni",
            "--target",
            "named",
            "--verbose",
        ])
        .unwrap();
    let sync = scripted
        .subcommand_matches("standards")
        .unwrap()
        .subcommand_matches("sync")
        .unwrap();
    assert!(sync.get_flag("delete_unmanaged"));
    assert!(sync.get_flag("yes"));
    assert!(sync.get_flag("force"));
    assert!(sync.get_flag("non_interactive"));
    assert!(sync.get_flag("verbose"));
    assert_eq!(
        sync.get_many::<String>("keep")
            .unwrap()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["meta/", "old-*"]
    );

    for option in ["--yes", "--force"] {
        assert!(
            registry
                .clap_command()
                .try_get_matches_from(["test", "standards", "sync", option])
                .is_err()
        );
    }
    let help = registry
        .clap_command()
        .try_get_matches_from(["test", "standards", "sync", "--help"])
        .unwrap_err()
        .to_string();
    for detail in [
        "DESTRUCTIVE",
        ".github/labels.yml",
        "--yes",
        "--target",
        "--keep",
        "--force",
        "exact label name",
        "family prefix",
        "trailing `*` glob",
        "case-insensitive",
        "never bypasses protected patterns or confirmation",
        "read remote labels",
        "no `[Ailura]` marker",
    ] {
        assert!(help.contains(detail), "Missing {detail:?} in:\n{help}");
    }
}

#[test]
fn registered_adoption_schema_preserves_conflicts_and_short_aliases() {
    let registry = registered_commands();
    for conflict in [["--deploy", "--no-deploy"], ["--policy", "--no-policy"]] {
        let args = ["test", "standards", "init", conflict[0], conflict[1]];
        assert!(registry.clap_command().try_get_matches_from(args).is_err());
    }
    for flags in [["-i", "--non-interactive"], ["--interactive", "--ni"]] {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = registry.run(
            [
                "test",
                "standards",
                "init",
                flags[0],
                flags[1],
                "-o",
                "json",
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, std::process::ExitCode::from(2));
        let doc = serde_json::from_slice::<serde_json::Value>(&out).unwrap();
        assert!(doc.to_string().contains("invalid_usage"));
        assert!(err.is_empty());
    }
    let args = registry
        .clap_command()
        .try_get_matches_from(["test", "standards", "init", "-i"])
        .unwrap();
    assert!(args.get_flag("interactive"));
}
