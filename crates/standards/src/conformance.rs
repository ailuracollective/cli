//! Contract tests using the real registry and command adapters, without a network.
use std::cell::Cell;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use cli_core::{PromptError, Prompter, Registry, Services};
use serde_json::Value;

use crate::application::{
    adoption::SourcePort,
    labels::{DeleteReport, Label, SyncReport},
    ports::{
        CacheStore, RepositoryCache, SnapshotLocation, SnapshotReader, SourceProvider,
        SourceResult, SourcesGateway,
    },
    synchronization::{SyncRemotePort, SyncWorkspacePort},
};
use crate::bootstrap::{PlannedCommands, register_with_deps};
use crate::commands::{init::Init, lock::Lock, sync::Sync, update::Update};
use crate::domain::source::Source;
use crate::infrastructure::{
    adoption_gateway::{FsLockWorkspace, FsWorkspace},
    cache::Snapshot,
};
use crate::{Error, test_support::TempDir};

const COMMIT: &str = "1111111111111111111111111111111111111111";
const BYTES: &[u8] = b"raw\0\xff\r\nwithout-final-newline";

#[derive(Default)]
struct Log {
    sources: Vec<(String, Source, bool)>,
    reads: Vec<String>,
    writes: Vec<String>,
    deletions: Vec<String>,
}

struct FixturePorts {
    snapshot: PathBuf,
    remote: Vec<String>,
    activity: Mutex<Log>,
}

impl SourcePort for FixturePorts {
    fn resolve(
        &self,
        repo: &str,
        source: &Source,
        dry_run: bool,
    ) -> Result<(SnapshotLocation, String, String), Error> {
        self.activity
            .lock()
            .unwrap()
            .sources
            .push((repo.into(), source.clone(), dry_run));
        Ok((
            SnapshotLocation::new("acme/standard@v1.0.0", self.snapshot.clone()),
            "v1.0.0".into(),
            COMMIT.into(),
        ))
    }
}

impl SyncWorkspacePort for FixturePorts {
    fn load_labels(&self, path: &Path) -> Result<Vec<Label>, Error> {
        assert_eq!(path, Path::new(".github/labels.yml"));
        Ok(vec![Label {
            name: "type:bug".into(),
            color: "ff0000".into(),
            description: "[Ailura] Bug".into(),
        }])
    }

    fn current_target_repo(&self) -> Option<String> {
        Some("acme/origin".into())
    }
}

impl SyncRemotePort for FixturePorts {
    fn list(&self, repo: &str) -> Result<Vec<String>, Error> {
        self.activity.lock().unwrap().reads.push(repo.into());
        Ok(self.remote.clone())
    }

    fn sync(&self, repo: &str, _: &[Label], _: &[String]) -> SyncReport {
        self.activity.lock().unwrap().writes.push(repo.into());
        SyncReport::default()
    }

    fn delete_planned(&self, repo: &str, planned: &[String]) -> DeleteReport {
        let mut log = self.activity.lock().unwrap();
        log.writes.push(repo.into());
        log.deletions.extend_from_slice(planned);
        DeleteReport {
            deleted: planned.to_vec(),
            ..Default::default()
        }
    }
}

struct FakeGateway(PathBuf);

impl SourcesGateway for FakeGateway {
    fn source_provider(&self, _: &str) -> SourceResult<Box<dyn SourceProvider>> {
        Ok(Box::new(FakeProvider))
    }

    fn cache_store(&self) -> SourceResult<Box<dyn CacheStore>> {
        Ok(Box::new(FakeCache(self.0.clone())))
    }

    fn snapshot_reader(&self, location: &SnapshotLocation) -> Box<dyn SnapshotReader> {
        Box::new(Snapshot::new(
            location.origin(),
            location.root().to_path_buf(),
        ))
    }
}

struct FakeProvider;

impl SourceProvider for FakeProvider {
    fn latest_release(&self) -> SourceResult<String> {
        Ok("v1.0.0".into())
    }
    fn versions(&self) -> SourceResult<Vec<String>> {
        Ok(vec!["v1.0.0".into()])
    }
    fn resolve_commit(&self, _: &str) -> SourceResult<String> {
        Ok(COMMIT.into())
    }
    fn fetch(&self, _: &str) -> SourceResult<Vec<u8>> {
        panic!("the fixture snapshot is cached")
    }
}

#[derive(Clone)]
struct FakeCache(PathBuf);

impl CacheStore for FakeCache {
    fn for_repository(&self, _: &str) -> SourceResult<Box<dyn RepositoryCache>> {
        Ok(Box::new(self.clone()))
    }
    fn disposable(&self) -> SourceResult<Box<dyn RepositoryCache>> {
        panic!("not needed for the cached read commands")
    }
    fn root_label(&self) -> String {
        "test-cache".into()
    }
}

impl RepositoryCache for FakeCache {
    fn cached_with_commit(&self, version: &str) -> SourceResult<Option<(PathBuf, String)>> {
        assert_eq!(version, "v1.0.0");
        Ok(Some((self.0.clone(), COMMIT.into())))
    }
    fn object(&self, _: &str) -> SourceResult<Option<PathBuf>> {
        Ok(Some(self.0.clone()))
    }
    fn publish(&self, _: &str, _: &[u8]) -> SourceResult<PathBuf> {
        panic!("must not publish")
    }
    fn remember(&self, _: &str, _: &str) -> SourceResult<()> {
        Ok(())
    }
    fn installed(&self) -> SourceResult<Vec<String>> {
        Ok(vec!["v1.0.0".into()])
    }
    fn root_label(&self) -> String {
        "test-cache".into()
    }
}

struct Fixture {
    _snapshot: TempDir,
    target: TempDir,
    ports: Arc<FixturePorts>,
    registry: Registry,
}

fn write_at(root: &Path, path: &str, bytes: &[u8]) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, bytes).unwrap();
}

impl Fixture {
    fn new(remote: Vec<String>) -> Self {
        let snapshot = TempDir::new();
        for path in [
            ".github/CONTRACT.yml",
            ".github/ISSUE_STANDARD.md",
            ".github/ISSUE_TEMPLATE/bug.yml",
            ".github/PULL_REQUEST_TEMPLATE/test.md",
            "docs/agent-handoff.md",
        ] {
            write_at(snapshot.path(), path, b"fixture\n");
        }
        write_at(snapshot.path(), ".github/octets", BYTES);
        write_at(snapshot.path(), ".ailura/standards/labels.toml", b"[[labels]]\nname = \"type:bug\"\ncolor = \"ff0000\"\ndescription = \"[Ailura] Bug\"\n");

        let ports = Arc::new(FixturePorts {
            snapshot: snapshot.path().to_path_buf(),
            remote,
            activity: Mutex::new(Log::default()),
        });
        let mut registry = Registry::new("ailura", "0.0.0", "conformance fixture");
        register_with_deps(
            &mut registry,
            Arc::new(FakeGateway(snapshot.path().to_path_buf())),
            PlannedCommands {
                init: Init::with_ports(Arc::new(FsWorkspace), ports.clone()),
                update: Update::with_ports(Arc::new(FsWorkspace), ports.clone()),
                lock: Lock::with_ports(Arc::new(FsLockWorkspace), ports.clone()),
                sync: Sync::with_ports(ports.clone(), ports.clone()),
            },
        )
        .unwrap();
        Self {
            _snapshot: snapshot,
            target: TempDir::new(),
            ports,
            registry,
        }
    }

    fn args<'a>(&'a self, command: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec![
            "ailura",
            "standards",
            "-r",
            "acme/standard",
            "--rev",
            "v1.0.0",
            command,
            "--path",
            self.target.path().to_str().unwrap(),
            "--no-policy",
            "--no-conventions",
            "--no-status-comment",
            "--keep-codeowners",
            "--no-release",
        ];
        args.extend_from_slice(extra);
        args
    }

    fn run(&self, args: &[&str], prompter: Option<&dyn Prompter>, is_tty: bool) -> Captured {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = self.registry.run_with_services(
            args.iter().copied(),
            &mut stdout,
            &mut stderr,
            Services {
                prompter,
                clipboard: None,
                is_tty,
            },
        );
        Captured {
            code,
            stdout,
            stderr,
        }
    }
}

struct Captured {
    code: ExitCode,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn single_json(stdout: &[u8]) -> Value {
    assert_eq!(
        stdout.iter().filter(|&&byte| byte == b'\n').count(),
        1,
        "{stdout:?}"
    );
    serde_json::from_slice(stdout).expect("one complete JSON document")
}

impl Captured {
    fn json(&self, code: u8) -> Value {
        assert_eq!(
            self.code,
            ExitCode::from(code),
            "stderr={:?}, stdout={:?}",
            String::from_utf8_lossy(&self.stderr),
            String::from_utf8_lossy(&self.stdout)
        );
        assert!(self.stderr.is_empty(), "{:?}", self.stderr);
        single_json(&self.stdout)
    }
}

struct Prompt {
    calls: Cell<usize>,
    answer: Result<bool, PromptError>,
}

impl Prompt {
    fn new(answer: Result<bool, PromptError>) -> Self {
        Self {
            calls: Cell::new(0),
            answer,
        }
    }
}

impl Prompter for Prompt {
    fn text(&self, _: &str, _: Option<&str>) -> Result<String, PromptError> {
        panic!("unexpected text prompt")
    }
    fn select(&self, _: &str, _: &[&str], _: usize) -> Result<usize, PromptError> {
        panic!("unexpected selection prompt")
    }
    fn confirm(&self, _: &str, _: bool) -> Result<bool, PromptError> {
        self.calls.set(self.calls.get() + 1);
        self.answer.clone()
    }
}

#[test]
fn registered_raw_show_preserves_arbitrary_bytes_and_json_remains_text_only() {
    let fixture = Fixture::new(vec![]);
    let command = ["ailura", "s", "-r", "acme/standard", "sh", ".github/octets"];
    let raw = fixture.run(&[command.as_slice(), &["-o", "raw"]].concat(), None, false);
    assert_eq!(raw.code, ExitCode::SUCCESS);
    assert_eq!(raw.stdout, BYTES);
    assert!(raw.stderr.is_empty());
    let json = fixture
        .run(&[command.as_slice(), &["-o", "json"]].concat(), None, false)
        .json(1);
    assert_eq!(json["error"]["code"], "not_text");
}

#[test]
fn real_init_update_and_lock_simulate_without_target_mutation() {
    let fixture = Fixture::new(vec![]);
    let dry = [
        "--dry-run",
        "--no-handoff",
        "--non-interactive",
        "-o",
        "json",
    ];
    for command in ["init", "update"] {
        let doc = fixture
            .run(&fixture.args(command, &dry), None, false)
            .json(0);
        assert_eq!(doc["command"], command);
        assert_eq!(doc["dry_run"], true);
        assert_eq!(std::fs::read_dir(fixture.target.path()).unwrap().count(), 0);
    }
    let apply = fixture
        .run(
            &fixture.args("init", &["--no-handoff", "--non-interactive", "-o", "json"]),
            None,
            false,
        )
        .json(0);
    assert_eq!(apply["applied"], true);
    write_at(
        fixture.target.path(),
        ".github/workflows/policy.yml",
        b"fixture\n",
    );
    write_at(
        fixture.target.path(),
        ".agents/organization-conventions.md",
        b"fixture\n",
    );
    let target = fixture.target.path().to_str().unwrap();
    let locked = fixture
        .run(
            &[
                "ailura",
                "s",
                "-r",
                "acme/standard",
                "lock",
                "--path",
                target,
                "--dry-run",
                "-o",
                "json",
            ],
            None,
            false,
        )
        .json(0);
    assert_eq!(locked["dry_run"], true);
    assert_eq!(locked["written"], false);
    assert!(
        !fixture
            .target
            .path()
            .join(".ailura/standards/manifest.lock")
            .exists()
    );
    let update = fixture
        .run(
            &fixture.args(
                "update",
                &["--no-handoff", "--non-interactive", "-o", "json"],
            ),
            None,
            false,
        )
        .json(0);
    assert_eq!(update["applied"], true);
    let locked = fixture
        .run(
            &[
                "ailura",
                "s",
                "-r",
                "acme/standard",
                "l",
                "--path",
                target,
                "-o",
                "json",
            ],
            None,
            false,
        )
        .json(0);
    assert_eq!(locked["written"], true);
    let written = std::fs::read_to_string(
        fixture
            .target
            .path()
            .join(".ailura/standards/manifest.lock"),
    )
    .unwrap();
    assert!(written.contains(COMMIT));
    let log = fixture.ports.activity.lock().unwrap();
    assert_eq!(
        log.sources.iter().map(|x| x.2).collect::<Vec<_>>(),
        [true, true, false, true, false, false]
    );
}

#[test]
fn registered_prompt_choice_matches_flags_and_cancellation_does_not_write() {
    let from_prompt = Fixture::new(vec![]);
    let from_flag = Fixture::new(vec![]);
    let yes = Prompt::new(Ok(true));
    let hostile = Prompt::new(Err(PromptError::Cancelled));
    let prompt = from_prompt
        .run(
            &from_prompt.args("init", &["--interactive", "--no-handoff", "-o", "json"]),
            Some(&yes),
            true,
        )
        .json(0);
    let flag = from_flag
        .run(
            &from_flag.args("init", &["--deploy", "--no-handoff", "-o", "json"]),
            Some(&hostile),
            true,
        )
        .json(0);
    assert_eq!(prompt["applied"], true);
    assert_eq!(flag["applied"], true);
    let manifest = ".ailura/standards/manifest.toml";
    assert_eq!(
        std::fs::read(from_prompt.target.path().join(manifest)).unwrap(),
        std::fs::read(from_flag.target.path().join(manifest)).unwrap()
    );
    assert_eq!(yes.calls.get(), 1);
    assert_eq!(hostile.calls.get(), 0, "JSON must not prompt implicitly");

    let cancelled = Fixture::new(vec![]);
    let args = cancelled.args("init", &["--interactive", "--no-handoff", "-o", "json"]);
    assert_eq!(
        cancelled.run(&args, Some(&hostile), true).json(1)["error"]["code"],
        "cancelled"
    );
    assert_eq!(
        cancelled.run(&args, Some(&hostile), false).json(2)["error"]["code"],
        "invalid_usage"
    );
    assert_eq!(hostile.calls.get(), 1);
    assert!(cancelled.ports.activity.lock().unwrap().sources.is_empty());
    assert_eq!(
        std::fs::read_dir(cancelled.target.path()).unwrap().count(),
        0
    );
}

#[test]
fn registered_handoff_failure_returns_one_document_and_preserves_applied_state() {
    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "handoff stream closed",
            ))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let fixture = Fixture::new(vec![]);
    let mut out = Vec::new();
    let args = fixture.args(
        "init",
        &["--handoff", "console", "--non-interactive", "-o", "json"],
    );
    let code = fixture.registry.run_with_services(
        args,
        &mut out,
        &mut FailingWriter,
        Services {
            is_tty: false,
            prompter: None,
            clipboard: None,
        },
    );
    assert_eq!(code, ExitCode::from(1));
    let doc = single_json(&out);
    assert_eq!(doc["status"], "applied_with_handoff_error");
    assert_eq!(doc["error"]["code"], "handoff_output_failed");
    assert_eq!(doc["result"]["applied"], true);
    assert!(
        fixture
            .target
            .path()
            .join(".ailura/standards/manifest.toml")
            .exists()
    );
}

#[test]
fn registered_sync_distinguishes_source_target_and_enforces_all_deletion_gates() {
    let protected = [
        "AI",
        "ai/keep",
        "factory/run",
        "release/final",
        "autorelease-bot",
        "keep:local",
    ];
    let removable = (0..11).map(|i| format!("old:{i}")).collect::<Vec<_>>();
    let fixture = Fixture::new(
        protected
            .iter()
            .map(ToString::to_string)
            .chain(removable.clone())
            .collect(),
    );
    let args = [
        "ailura",
        "s",
        "sy",
        "acme/target",
        "--target",
        "named",
        "--keep",
        "keep:*",
        "--delete-unmanaged",
    ];
    let invoke = |extra: &[&str]| fixture.run(&[args.as_slice(), extra].concat(), None, false);
    let dry = invoke(&["--dry-run", "-o", "json"]).json(0);
    assert_eq!(dry["delete"], removable.len());
    assert_eq!(
        invoke(&["--yes", "-o", "json"]).json(1)["error"]["code"],
        "deletion_threshold_exceeded"
    );
    assert_eq!(
        invoke(&["--force", "-o", "json"]).json(1)["error"]["code"],
        "confirmation_required"
    );
    {
        let log = fixture.ports.activity.lock().unwrap();
        assert_eq!(log.reads, ["acme/target"; 3]);
        assert!(log.writes.is_empty());
        assert!(log.deletions.is_empty());
    }
    let no = Prompt::new(Ok(false));
    let cancelled = fixture.run(&[args.as_slice(), &["--force"]].concat(), Some(&no), true);
    assert_eq!(cancelled.code, ExitCode::from(1));
    assert!(String::from_utf8_lossy(&cancelled.stderr).contains("operation cancelled"));
    assert_eq!(no.calls.get(), 1);
    assert!(fixture.ports.activity.lock().unwrap().writes.is_empty());

    let applied = invoke(&["--force", "--yes", "-o", "json"]).json(0);
    assert_eq!(applied["deleted"], removable.len());
    let wrong_scope = fixture
        .run(
            &[
                "ailura",
                "s",
                "-r",
                "acme/source",
                "sync",
                "acme/target",
                "--target",
                "named",
                "-o",
                "json",
            ],
            None,
            false,
        )
        .json(2);
    assert_eq!(wrong_scope["error"]["code"], "invalid_usage");
    let log = fixture.ports.activity.lock().unwrap();
    assert_eq!(log.writes, ["acme/target", "acme/target"]);
    assert_eq!(log.deletions, removable);
    assert!(
        log.sources.is_empty(),
        "sync must not resolve an adoption source"
    );
}
