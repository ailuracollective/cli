use std::io;
use std::process::ExitCode;

use clap::Args;
use cli_core::{
    Authorization, CommandContext, CommandMetadata, CommandResult, Plan, PlannedCapabilities,
    PlannedCommand, Registry, RenderOutput, run_with_registry,
};
use serde::Serialize;

#[derive(Clone, Debug)]
struct P {
    confirm: bool,
    protect: bool,
}
impl Plan for P {
    fn requires_confirmation(&self) -> bool {
        self.confirm
    }
    fn protection_error(&self) -> Option<cli_core::CommandError> {
        if self.protect {
            Some(cli_core::CommandError::new("protected", "protected", 1))
        } else {
            None
        }
    }
}

#[derive(Args, Debug)]
struct In {
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    yes: bool,
}

#[derive(Serialize, Debug)]
struct Out {
    applied: bool,
    value: String,
}
impl RenderOutput for Out {
    fn render_human(&self, out: &mut dyn io::Write) -> io::Result<()> {
        writeln!(out, "applied={}", self.value)
    }
}

#[derive(Serialize, Debug)]
struct Sim {
    will_apply: bool,
    value: String,
}
impl RenderOutput for Sim {
    fn render_human(&self, out: &mut dyn io::Write) -> io::Result<()> {
        writeln!(out, "simulated={}", self.value)
    }
}

#[derive(Clone)]
struct Cmd {
    confirm: bool,
    protect: bool,
    handoff_fail: bool,
}
impl PlannedCommand for Cmd {
    type Input = In;
    type Plan = P;
    type Output = Out;
    type Simulation = Sim;
    type Handoff = &'static str;
    fn metadata() -> CommandMetadata {
        CommandMetadata::new("demo", "demo")
    }
    fn capabilities() -> PlannedCapabilities {
        PlannedCapabilities {
            dry_run: true,
            confirm: true,
            force: false,
        }
    }
    fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization {
        Authorization {
            dry_run: input.dry_run,
            yes: input.yes,
            force: false,
            interactive: ctx.services.is_tty,
        }
    }
    fn prepare(&self, _input: In, _ctx: &mut CommandContext<'_>) -> CommandResult<Self::Plan> {
        Ok(P {
            confirm: self.confirm,
            protect: self.protect,
        })
    }
    fn simulate(
        &self,
        _plan: &Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Simulation> {
        Ok(Sim {
            will_apply: true,
            value: "x".into(),
        })
    }
    fn apply(
        &self,
        _plan: Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(Out {
            applied: true,
            value: "x".into(),
        })
    }
    fn prepare_handoff(
        &self,
        _plan: &Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Handoff> {
        Ok("h")
    }
    fn emit_handoff(
        &self,
        _handoff: Self::Handoff,
        _output: &Self::Output,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<()> {
        if self.handoff_fail {
            Err(cli_core::CommandError::runtime(
                "handoff_failed",
                "clipboard unavailable",
            ))
        } else {
            Ok(())
        }
    }
}

fn run(args: &[&str], cmd: Cmd) -> (ExitCode, String, String) {
    let mut reg = Registry::new("app", "0.0.0", "t");
    reg.register_planned(cmd).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_with_registry(&reg, args.iter().copied(), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn simulation_json_is_one_document() {
    let (code, out, err) = run(
        &["app", "demo", "--dry-run", "-o", "json"],
        Cmd {
            confirm: true,
            protect: false,
            handoff_fail: false,
        },
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(err, "");
    let v: serde_json::Value = serde_json::from_str(&out).expect("one json doc");
    assert_eq!(v["will_apply"], true);
    assert_eq!(out.matches('\n').count(), 1);
}

#[test]
fn post_apply_handoff_failure_json_is_one_document_with_applied_state() {
    let (code, out, err) = run(
        &["app", "demo", "-o", "json"],
        Cmd {
            confirm: false,
            protect: false,
            handoff_fail: true,
        },
    );
    assert_eq!(code, ExitCode::from(1));
    let v: serde_json::Value = serde_json::from_str(&out).expect("one json doc");
    assert_eq!(v["status"], "applied_with_handoff_error");
    assert_eq!(v["result"]["applied"], true);
    assert_eq!(v["error"]["code"], "handoff_failed");
    assert_eq!(out.matches('\n').count(), 1);
    // no second json doc on stderr
    assert!(err.is_empty() || !err.trim_start().starts_with('{'));
}

#[test]
fn dry_run_does_not_apply_or_require_confirmation() {
    let (code, out, err) = run(
        &["app", "demo", "--dry-run", "-o", "json"],
        Cmd {
            confirm: true,
            protect: false,
            handoff_fail: false,
        },
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(err, "");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["value"], "x");
}

#[test]
fn json_mode_never_prompts_for_confirmation() {
    let (code, out, err) = run(
        &["app", "demo", "-o", "json"],
        Cmd {
            confirm: true,
            protect: false,
            handoff_fail: false,
        },
    );
    assert_eq!(code, ExitCode::from(1));
    assert_eq!(err, "");
    let v: serde_json::Value = serde_json::from_str(&out).expect("one json doc");
    assert_eq!(v["error"]["code"], "confirmation_required");
}

#[test]
fn unsupported_dry_run_flag_is_invalid_usage() {
    // command declares dry_run capability false? our Cmd declares true; build one without
    #[derive(Clone)]
    struct NoDry;
    impl PlannedCommand for NoDry {
        type Input = In;
        type Plan = P;
        type Output = Out;
        type Simulation = Sim;
        type Handoff = ();
        fn metadata() -> CommandMetadata {
            CommandMetadata::new("demo", "demo")
        }
        fn capabilities() -> PlannedCapabilities {
            PlannedCapabilities {
                dry_run: false,
                confirm: false,
                force: false,
            }
        }
        fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization {
            Authorization {
                dry_run: input.dry_run,
                yes: input.yes,
                force: false,
                interactive: ctx.services.is_tty,
            }
        }
        fn prepare(&self, _i: In, _c: &mut CommandContext<'_>) -> CommandResult<Self::Plan> {
            Ok(P {
                confirm: false,
                protect: false,
            })
        }
        fn simulate(
            &self,
            _p: &Self::Plan,
            _c: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Simulation> {
            Ok(Sim {
                will_apply: true,
                value: "x".into(),
            })
        }
        fn apply(
            &self,
            _p: Self::Plan,
            _c: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(Out {
                applied: true,
                value: "x".into(),
            })
        }
    }
    let mut reg = Registry::new("app", "0.0.0", "t");
    reg.register_planned(NoDry).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_with_registry(&reg, ["app", "demo", "--dry-run"], &mut out, &mut err);
    assert_eq!(code, ExitCode::from(2));
    let err = String::from_utf8(err).unwrap();
    assert!(err.contains("not supported"), "stderr: {err}");
}

#[test]
fn interactive_and_non_interactive_conflict() {
    let (code, out, err) = run(
        &["app", "demo", "--interactive", "--non-interactive"],
        Cmd {
            confirm: false,
            protect: false,
            handoff_fail: false,
        },
    );
    assert_eq!(code, ExitCode::from(2));
    assert!(err.contains("mutually exclusive"), "stderr: {err}");
    assert!(out.is_empty());
}

#[test]
fn ni_alias_conflicts_with_interactive() {
    let (code, _out, err) = run(
        &["app", "demo", "-i", "--ni"],
        Cmd {
            confirm: false,
            protect: false,
            handoff_fail: false,
        },
    );
    assert_eq!(code, ExitCode::from(2));
    assert!(err.contains("mutually exclusive"), "stderr: {err}");
}

#[test]
fn explicit_interactive_requires_tty() {
    // In test environment stdin is not a TTY.
    let (code, _out, err) = run(
        &["app", "demo", "--interactive"],
        Cmd {
            confirm: false,
            protect: false,
            handoff_fail: false,
        },
    );
    assert_eq!(code, ExitCode::from(2));
    assert!(err.contains("requires a terminal"), "stderr: {err}");
}
