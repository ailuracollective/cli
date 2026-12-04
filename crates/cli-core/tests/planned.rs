use std::io;
use std::process::ExitCode;

use clap::Args;
use cli_core::{
    Authorization, CommandContext, CommandMetadata, CommandResult, Plan, PlannedCapabilities,
    PlannedCommand, Registry, RenderOutput, run_with_registry,
};
use serde::Serialize;

#[derive(Clone, Debug)]
struct SpyPlan {
    needs_confirm: bool,
}

impl Plan for SpyPlan {
    fn requires_confirmation(&self) -> bool {
        self.needs_confirm
    }
}

struct Obs;

#[derive(Args, Debug)]
struct A {
    #[arg(long)]
    dry_run: bool,
}

#[derive(Serialize)]
struct O {
    n: u8,
}

impl RenderOutput for O {
    fn render_human(&self, out: &mut dyn io::Write) -> io::Result<()> {
        writeln!(out, "applied")
    }
}

#[derive(Serialize)]
struct Sim {
    simulated: bool,
}

impl RenderOutput for Sim {
    fn render_human(&self, out: &mut dyn io::Write) -> io::Result<()> {
        writeln!(out, "simulated")
    }
}

impl PlannedCommand for Obs {
    type Input = A;
    type Plan = SpyPlan;
    type Output = O;
    type Simulation = Sim;
    type Handoff = ();

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("obs", "obs")
    }

    fn capabilities() -> PlannedCapabilities {
        PlannedCapabilities {
            dry_run: true,
            confirm: false,
            force: false,
        }
    }

    fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization {
        Authorization {
            dry_run: input.dry_run,
            yes: false,
            force: false,
            interactive: ctx.services.is_tty,
        }
    }

    fn prepare(
        &self,
        _input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Plan> {
        Ok(SpyPlan {
            needs_confirm: true,
        })
    }

    fn simulate(
        &self,
        _plan: &Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Simulation> {
        Ok(Sim { simulated: true })
    }

    fn apply(
        &self,
        _plan: Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        // If this runs during dry-run, the test fails.
        Ok(O { n: 1 })
    }
}

#[test]
fn planned_registration_enables_dry_run_without_apply_or_auth() {
    let mut registry = Registry::new("app", "0.0.0", "test");
    registry.register_planned(Obs).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run_with_registry(&registry, ["app", "obs", "--dry-run"], &mut out, &mut err);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(out).unwrap(), "simulated\n");
    assert_eq!(String::from_utf8(err).unwrap(), "");
}
