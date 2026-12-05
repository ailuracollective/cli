use std::io::Write;
use std::sync::Arc;

use cli_core::{
    Authorization, CommandContext, CommandError, CommandMetadata, CommandResult, OutputFormat,
    PlannedCapabilities, PlannedCommand, RenderOutput,
};
use serde::Serialize;

use crate::application::locking::{
    self, LockPlan, LockSourcePort, LockWorkspacePort, PrepareLockInput,
};
use crate::commands::inputs::lock::LockInput;
use crate::commands::shared::scope::ScopeArgs;
use crate::infrastructure::adoption_gateway::{FsLockWorkspace, GitHubLockSource};

pub struct Lock {
    workspace: Arc<dyn LockWorkspacePort>,
    source: Arc<dyn LockSourcePort>,
}

impl Default for Lock {
    fn default() -> Self {
        Self::new()
    }
}

impl Lock {
    pub fn new() -> Self {
        Self {
            workspace: Arc::new(FsLockWorkspace),
            source: Arc::new(GitHubLockSource),
        }
    }

    pub fn with_ports(
        workspace: Arc<dyn LockWorkspacePort>,
        source: Arc<dyn LockSourcePort>,
    ) -> Self {
        Self { workspace, source }
    }
}

#[derive(clap::Args)]
pub struct LockArgs {
    #[command(flatten)]
    pub scope: ScopeArgs,
    #[command(flatten)]
    pub input: LockInput,
}

#[derive(Debug, Clone, Serialize)]
pub struct LockOutput {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub written: bool,
    pub pending: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LockSimulation {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub written: bool,
    pub pending: Vec<String>,
}

impl RenderOutput for LockSimulation {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        writeln!(stdout, "dry-run: lock evaluated for {}", self.path)
    }
}

impl RenderOutput for LockOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> std::io::Result<()> {
        writeln!(stdout, "locked standards in {}", self.path)
    }
}

impl PlannedCommand for Lock {
    type Input = LockArgs;
    type Plan = LockPlan;
    type Output = LockOutput;
    type Simulation = LockSimulation;
    type Handoff = ();

    fn metadata() -> CommandMetadata {
        CommandMetadata::new(
            "lock",
            "Finalize the adoption record after implementation and required adaptations are completed.",
        )
        .with_aliases(&["l"])
    }

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json]
    }

    fn capabilities() -> PlannedCapabilities {
        LockInput::capabilities()
    }

    fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization {
        input.input.authorization(ctx)
    }

    fn prepare(
        &self,
        input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Plan> {
        let repo = input.scope.repo().to_string();
        locking::prepare(
            self.workspace.as_ref(),
            self.source.as_ref(),
            PrepareLockInput {
                path: input.input.path,
                repo,
                branch: input.scope.branch,
                rev: input.scope.rev,
                dry_run: input.input.dry_run,
            },
        )
        .map_err(|e| e.to_command_error())
    }

    fn simulate(
        &self,
        plan: &Self::Plan,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Simulation> {
        if !plan.pending.is_empty() {
            let msg = format!(
                "lock has {} pending change(s); complete required adaptations before locking",
                plan.pending.len()
            );
            match ctx.format {
                OutputFormat::Json => {
                    let doc = serde_json::json!({
                        "status":"failed",
                        "report":{"command":"lock","path":plan.path.display().to_string(),"dry_run":true,"written":false,"pending":plan.pending},
                        "error":{"code":"pending_changes","message":msg}
                    });
                    let _ = cli_core::output::write_json_line(ctx.stdout, &doc);
                }
                OutputFormat::Human | OutputFormat::Raw => {
                    let _ = writeln!(ctx.stderr, "{msg}");
                    for p in &plan.pending {
                        let _ = writeln!(ctx.stderr, "warning: {p}");
                    }
                }
            }
            return Err(CommandError::new("pending_changes", msg, 1).with_reported());
        }
        Ok(LockSimulation {
            command: "lock",
            path: plan.path.display().to_string(),
            dry_run: true,
            written: false,
            pending: plan.pending.clone(),
        })
    }

    fn apply(&self, plan: Self::Plan, ctx: &mut CommandContext<'_>) -> CommandResult<Self::Output> {
        let path = plan.path.display().to_string();
        let pending = plan.pending.clone();
        if !pending.is_empty() {
            let msg = format!(
                "lock has {} pending change(s); complete required adaptations before locking",
                pending.len()
            );
            match ctx.format {
                OutputFormat::Json => {
                    let doc = serde_json::json!({
                        "status":"failed",
                        "report":{"command":"lock","path":path,"dry_run":false,"written":false,"pending":pending},
                        "error":{"code":"pending_changes","message":msg}
                    });
                    let _ = cli_core::output::write_json_line(ctx.stdout, &doc);
                }
                OutputFormat::Human | OutputFormat::Raw => {
                    let _ = writeln!(ctx.stderr, "{msg}");
                    for p in &pending {
                        let _ = writeln!(ctx.stderr, "warning: {p}");
                    }
                }
            }
            return Err(CommandError::new("pending_changes", msg, 1).with_reported());
        }
        match locking::apply(self.workspace.as_ref(), plan) {
            Ok(_) => Ok(LockOutput {
                command: "lock",
                path,
                dry_run: false,
                written: true,
                pending,
            }),
            Err(e) => {
                let msg = e.to_string();
                let code = e.to_command_error().code().to_string();
                match ctx.format {
                    OutputFormat::Json => {
                        let doc = serde_json::json!({
                            "status": "failed",
                            "report": {
                                "command": "lock",
                                "path": path,
                                "dry_run": false,
                                "written": false,
                                "pending": Vec::<String>::new(),
                            },
                            "error": {"code": code, "message": msg}
                        });
                        let _ = cli_core::output::write_json_line(ctx.stdout, &doc);
                    }
                    OutputFormat::Human | OutputFormat::Raw => {
                        let _ = writeln!(ctx.stderr, "{msg}");
                    }
                }
                Err(CommandError::new(code, msg, 1).with_reported())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::locking::{LockSourcePort, LockWorkspacePort};
    use crate::application::sources::SourceKind;
    use crate::infrastructure::cache::Snapshot;
    use ailura_standard::config::Config;
    use ailura_standard::manifest::{self, Manifest};
    use ailura_standard::overrides;
    use cli_core::{CommandContext, OutputFormat, PlannedOutcome, Services, run_planned};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeWorkspace {
        writes: AtomicUsize,
    }
    impl FakeWorkspace {
        fn new() -> Self {
            Self {
                writes: AtomicUsize::new(0),
            }
        }
    }
    impl LockWorkspacePort for FakeWorkspace {
        fn load_manifest(
            &self,
            root: &Path,
        ) -> Result<Option<manifest::LoadedManifest>, crate::Error> {
            Ok(Manifest::load(root)?)
        }
        fn load_overrides(&self, root: &Path) -> Result<overrides::LoadedOverrides, crate::Error> {
            Ok(overrides::load(root)?)
        }
        fn read_optional_text(&self, path: &Path) -> Result<Option<String>, crate::Error> {
            if path.is_file() {
                Ok(Some(fs::read_to_string(path)?))
            } else {
                Ok(None)
            }
        }
        fn load_legacy_config(&self, root: &Path) -> Result<Config, crate::Error> {
            Ok(Config::load(root)?)
        }
        fn save_lockfile(
            &self,
            root: &Path,
            lock: &ailura_standard::lockfile::Lockfile,
        ) -> Result<(), crate::Error> {
            self.writes.fetch_add(1, Ordering::Relaxed);
            lock.save(root)?;
            Ok(())
        }
    }

    struct FakeSource {
        snapshot_root: PathBuf,
    }
    impl LockSourcePort for FakeSource {
        fn resolve(
            &self,
            _repo: &str,
            source: &SourceKind,
            _dry_run: bool,
        ) -> Result<(Snapshot, String, String), crate::Error> {
            let snap = Snapshot::new("fake", self.snapshot_root.clone());
            let reference = match source {
                SourceKind::Rev(v) => v.clone(),
                SourceKind::Branch => "main".into(),
                SourceKind::LatestRelease => "v1.0.0".into(),
            };
            Ok((
                snap,
                reference,
                "1111111111111111111111111111111111111111".to_string(),
            ))
        }
    }

    fn tempdir(name: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ailura-lock-test-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_manifest(root: &Path) {
        let dir = root.join(".ailura/standards");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("manifest.toml"), "schema-version = 1\nmodules = [\"github-labels\"]\n\n[source]\nchannel = \"release\"\nversion = \"1.0.0\"\n\n[project]\ntype = \"single\"\n").unwrap();
    }
    fn write_snapshot(root: &Path) {
        let dir = root.join(".ailura/standards");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("labels.toml"),
            "[[labels]]\nname = \"bug\"\ncolor = \"ff0000\"\ndescription = \"Bug\"\n",
        )
        .unwrap();
    }

    #[test]
    fn dry_run_does_not_write_lockfile() {
        let root = tempdir("dry");
        let snap = tempdir("dry-snap");
        write_manifest(&root);
        write_snapshot(&snap);
        fs::create_dir_all(root.join(".github")).unwrap();
        fs::write(
            root.join(".github/labels.yml"),
            "- name: bug\n  color: ff0000\n  description: Bug\n",
        )
        .unwrap();
        let ws = Arc::new(FakeWorkspace::new());
        let cmd = Lock::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                snapshot_root: snap.clone(),
            }),
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let input = LockArgs {
            scope: crate::commands::shared::scope::ScopeArgs {
                repo: Some("acme/std".into()),
                branch: false,
                rev: None,
            },
            input: LockInput {
                path: root.clone(),
                dry_run: true,
            },
        };
        let auth = Lock::authorization(&input, &ctx);
        let res = run_planned(&cmd, input, &mut ctx, auth, None);
        assert!(
            !root.join(".github/standards.lock").exists(),
            "dry-run must not write lockfile"
        );
        assert_eq!(ws.writes.load(Ordering::Relaxed), 0);
        // may succeed as simulation if no pending, or error if pending; either way no write
        if let Ok(PlannedOutcome::Simulated(sim)) = res {
            assert!(sim.dry_run);
            assert!(!sim.written);
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(snap);
    }

    #[test]
    fn pending_changes_yield_structured_error_and_no_write() {
        let root = tempdir("pending");
        let snap = tempdir("pending-snap");
        write_manifest(&root);
        write_snapshot(&snap);
        // no labels.yml => pending
        let ws = Arc::new(FakeWorkspace::new());
        let cmd = Lock::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                snapshot_root: snap.clone(),
            }),
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let input = LockArgs {
            scope: crate::commands::shared::scope::ScopeArgs {
                repo: Some("acme/std".into()),
                branch: false,
                rev: None,
            },
            input: LockInput {
                path: root.clone(),
                dry_run: false,
            },
        };
        let auth = Lock::authorization(&input, &ctx);
        let res = run_planned(&cmd, input, &mut ctx, auth, None);
        assert!(res.is_err(), "pending should error");
        let e = res.unwrap_err();
        assert_eq!(e.code(), "pending_changes", "msg={}", e.message_text());
        assert!(
            !root.join(".github/standards.lock").exists(),
            "must not write lockfile on pending"
        );
        assert_eq!(ws.writes.load(Ordering::Relaxed), 0);
        let stdout = String::from_utf8(out).unwrap();
        assert!(stdout.contains("\"status\":\"failed\""));
        assert!(stdout.contains("pending_changes"));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(snap);
    }

    #[test]
    fn label_collision_is_reported_as_pending_error() {
        let root = tempdir("collision");
        let snap = tempdir("collision-snap");
        write_manifest(&root);
        write_snapshot(&snap);
        // local override/extension colliding with core name "bug"
        let dir = root.join(".ailura/standards");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("overrides.toml"),
            "[[extensions]]\nname = \"bug\"\ncolor = \"00ff00\"\ndescription = \"collision\"\n",
        )
        .unwrap();
        // provide matching labels.yml so only collision is pending
        fs::create_dir_all(root.join(".github")).unwrap();
        fs::write(
            root.join(".github/labels.yml"),
            "- name: bug\n  color: ff0000\n  description: Bug\n",
        )
        .unwrap();
        let ws = Arc::new(FakeWorkspace::new());
        let cmd = Lock::with_ports(
            ws.clone(),
            Arc::new(FakeSource {
                snapshot_root: snap.clone(),
            }),
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut ctx = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Json,
            verbose: false,
            services: Services::default(),
        };
        let input = LockArgs {
            scope: crate::commands::shared::scope::ScopeArgs {
                repo: Some("acme/std".into()),
                branch: false,
                rev: None,
            },
            input: LockInput {
                path: root.clone(),
                dry_run: false,
            },
        };
        let auth = Lock::authorization(&input, &ctx);
        let res = run_planned(&cmd, input, &mut ctx, auth, None);
        assert!(res.is_err());
        let code = res.unwrap_err().code().to_string();
        assert!(
            code == "pending_changes"
                || code == "invalid_label_config"
                || code == "invalid_label_manifest",
            "unexpected code: {code}"
        );
        assert!(!root.join(".github/standards.lock").exists());
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(snap);
    }

    #[test]
    fn aliases_are_declared() {
        let md = Lock::metadata();
        assert!(md.aliases.contains(&"l"));
    }
}
