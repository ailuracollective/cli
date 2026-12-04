//! Planned command execution: prepare -> authorize -> apply (or simulate).
//!
//! The runtime owns the pipeline. Domain code prepares a read-only plan and
//! applies it; it never owns dry-run/confirmation/force policy.

use std::io;

use clap::{Args, FromArgMatches};
use serde::Serialize;

use crate::runtime::command::{CommandContext, CommandError, CommandMetadata, CommandResult};
use crate::runtime::output::{OutputFormat, RenderOutput};

/// Capabilities declared by a planned command. The runtime exposes only the
/// flags/capabilities that are supported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlannedCapabilities {
    pub dry_run: bool,
    pub confirm: bool,
    pub force: bool,
}

/// Authorization inputs resolved by the runtime.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Authorization {
    pub dry_run: bool,
    /// Explicit confirmation/authorization to proceed (e.g. -y/--yes).
    pub yes: bool,
    /// Force override for conflicts where the domain allows it.
    pub force: bool,
    /// Whether an interactive terminal is available for confirmation prompts.
    pub interactive: bool,
}

/// A prepared plan. Planning is read-only with respect to the domain.
pub trait Plan {
    /// True when applying this plan would perform changes that require explicit
    /// authorization when applicable.
    fn requires_confirmation(&self) -> bool {
        false
    }

    /// A hard protection error. Force never bypasses protections.
    fn protection_error(&self) -> Option<CommandError> {
        None
    }

    /// Render a dry-run/simulation view. Must not mutate domain state.
    fn render_simulation(&self, stdout: &mut dyn io::Write) -> io::Result<()>;
}

/// A command with separate preparation and application phases.
pub trait PlannedCommand {
    type Input: Args + FromArgMatches;
    type Plan: Plan;
    type Output: Serialize + RenderOutput;
    /// Opaque handoff chosen before apply and emitted after apply.
    type Handoff: Default;

    fn metadata() -> CommandMetadata;

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json]
    }

    fn capabilities() -> PlannedCapabilities {
        PlannedCapabilities::default()
    }

    /// Extract runtime authorization from the parsed input.
    fn authorization(input: &Self::Input, ctx: &CommandContext<'_>) -> Authorization;

    /// Read-only preparation. Must not mutate domain state.
    fn prepare(
        &self,
        input: Self::Input,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Plan>;

    /// Apply a previously prepared plan.
    fn apply(&self, plan: Self::Plan, ctx: &mut CommandContext<'_>) -> CommandResult<Self::Output>;

    /// Choose handoff before apply. Must not mutate domain state.
    fn prepare_handoff(
        &self,
        _plan: &Self::Plan,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Handoff> {
        Ok(Self::Handoff::default())
    }

    /// Emit a previously chosen handoff after a successful apply.
    fn emit_handoff(
        &self,
        _handoff: Self::Handoff,
        _output: &Self::Output,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<()> {
        Ok(())
    }
}

/// The outcome of running a planned command through the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedOutcome<T> {
    /// Dry-run/simulation: prepare ran, apply did not.
    Simulated,
    /// Apply ran and handoff (if any) completed.
    Applied(T),
    /// Apply ran and completed, but handoff emission failed. The actual state
    /// is applied; callers must report both the applied output/state and the
    /// handoff failure.
    AppliedWithHandoffError {
        output: T,
        handoff_error: CommandError,
    },
}

/// Runtime errors specific to planned execution.
pub fn confirmation_required() -> CommandError {
    CommandError::new(
        "confirmation_required",
        "confirmation required: re-run with --yes in non-interactive mode",
        1,
    )
}

pub fn cancelled() -> CommandError {
    CommandError::new("cancelled", "operation cancelled", 1)
}

/// Confirmation callback used by the planned runtime.
pub type Confirmer<'a, P> = dyn FnMut(&P, &mut CommandContext<'_>) -> CommandResult<bool> + 'a;

/// Executes the planned pipeline.
///
/// Order: prepare -> (dry-run => simulate, return) -> protection check ->
/// authorization/confirmation -> prepare handoff -> apply -> emit handoff.
pub fn run_planned<C: PlannedCommand>(
    command: &C,
    input: C::Input,
    ctx: &mut CommandContext<'_>,
    auth: Authorization,
    confirm: Option<&mut Confirmer<'_, C::Plan>>,
) -> CommandResult<PlannedOutcome<C::Output>> {
    let plan = command.prepare(input, ctx)?;

    if auth.dry_run {
        plan.render_simulation(ctx.stdout)
            .map_err(CommandError::from)?;
        return Ok(PlannedOutcome::Simulated);
    }

    if let Some(err) = plan.protection_error() {
        return Err(err);
    }

    if plan.requires_confirmation() && !auth.yes {
        if !auth.interactive {
            return Err(confirmation_required());
        }
        let confirmer = confirm.ok_or_else(|| {
            CommandError::runtime(
                "confirmation_unavailable",
                "confirmation required but no confirmer is available",
            )
        })?;
        let approved = confirmer(&plan, ctx)?;
        if !approved {
            return Err(cancelled());
        }
    }

    let handoff = command.prepare_handoff(&plan, ctx)?;
    let output = command.apply(plan, ctx)?;
    match command.emit_handoff(handoff, &output, ctx) {
        Ok(()) => Ok(PlannedOutcome::Applied(output)),
        Err(handoff_error) => Ok(PlannedOutcome::AppliedWithHandoffError {
            output,
            handoff_error,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::io;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct SpyPlan {
        id: &'static str,
        needs_confirm: bool,
        protection: Option<&'static str>,
    }

    impl Plan for SpyPlan {
        fn requires_confirmation(&self) -> bool {
            self.needs_confirm
        }
        fn protection_error(&self) -> Option<CommandError> {
            self.protection
                .map(|m| CommandError::new("protected", m, 1))
        }
        fn render_simulation(&self, stdout: &mut dyn io::Write) -> io::Result<()> {
            writeln!(stdout, "SIM:{}", self.id)
        }
    }

    #[derive(Default)]
    struct Log {
        prepare: usize,
        apply: usize,
        prepare_handoff: usize,
        emit_handoff: usize,
        applied_plan: Option<&'static str>,
        handoff_seen_at_apply: Option<usize>,
    }

    struct Spy {
        log: RefCell<Log>,
        needs_confirm: bool,
        protection: Option<&'static str>,
        handoff_error: Option<&'static str>,
    }

    #[derive(Clone, Debug, Serialize)]
    struct Out {
        ok: bool,
    }
    impl RenderOutput for Out {
        fn render_human(&self, stdout: &mut dyn io::Write) -> io::Result<()> {
            writeln!(stdout, "ok={}", self.ok)
        }
    }

    #[derive(clap::Args)]
    struct In {}

    impl PlannedCommand for Spy {
        type Input = In;
        type Plan = SpyPlan;
        type Output = Out;
        type Handoff = &'static str;

        fn metadata() -> CommandMetadata {
            CommandMetadata::new("spy", "spy")
        }

        fn authorization(_input: &Self::Input, _ctx: &CommandContext<'_>) -> Authorization {
            Authorization::default()
        }

        fn prepare(&self, _input: In, _ctx: &mut CommandContext<'_>) -> CommandResult<Self::Plan> {
            self.log.borrow_mut().prepare += 1;
            Ok(SpyPlan {
                id: "plan-1",
                needs_confirm: self.needs_confirm,
                protection: self.protection,
            })
        }

        fn apply(
            &self,
            plan: Self::Plan,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            let mut log = self.log.borrow_mut();
            log.apply += 1;
            log.applied_plan = Some(plan.id);
            log.handoff_seen_at_apply = Some(log.prepare_handoff);
            Ok(Out { ok: true })
        }

        fn prepare_handoff(
            &self,
            _plan: &Self::Plan,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Handoff> {
            self.log.borrow_mut().prepare_handoff += 1;
            Ok("handoff-token")
        }

        fn emit_handoff(
            &self,
            _handoff: Self::Handoff,
            _output: &Self::Output,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<()> {
            self.log.borrow_mut().emit_handoff += 1;
            if let Some(msg) = self.handoff_error {
                return Err(CommandError::runtime("handoff_failed", msg));
            }
            Ok(())
        }
    }

    fn ctx() -> (Vec<u8>, Vec<u8>) {
        (Vec::new(), Vec::new())
    }

    fn run(
        spy: &Spy,
        auth: Authorization,
        confirm: Option<&mut Confirmer<'_, SpyPlan>>,
    ) -> (CommandResult<PlannedOutcome<Out>>, String) {
        let (mut out, mut err) = ctx();
        let mut context = CommandContext {
            stdout: &mut out,
            stderr: &mut err,
            format: OutputFormat::Human,
            verbose: false,
            services: crate::command::Services {
                prompter: None,
                clipboard: None,
                is_tty: auth.interactive,
            },
        };
        let res = run_planned(spy, In {}, &mut context, auth, confirm);
        (res, String::from_utf8(out).unwrap())
    }

    #[test]
    fn dry_run_calls_prepare_once_and_apply_zero_times() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: true,
            protection: None,
            handoff_error: None,
        };
        let (res, rendered) = run(
            &spy,
            Authorization {
                dry_run: true,
                yes: false,
                force: false,
                interactive: false,
            },
            None,
        );
        assert!(matches!(res.unwrap(), PlannedOutcome::Simulated));
        let log = spy.log.borrow();
        assert_eq!(log.prepare, 1);
        assert_eq!(log.apply, 0);
        assert_eq!(log.prepare_handoff, 0);
        assert_eq!(log.emit_handoff, 0);
        assert_eq!(rendered, "SIM:plan-1\n");
    }

    #[test]
    fn cancellation_calls_apply_zero_times() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: true,
            protection: None,
            handoff_error: None,
        };
        let mut confirmer = |_plan: &SpyPlan, _ctx: &mut CommandContext<'_>| Ok(false);
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: false,
                interactive: true,
            },
            Some(&mut confirmer),
        );
        let err = res.unwrap_err();
        assert_eq!(err.code(), "cancelled");
        let log = spy.log.borrow();
        assert_eq!(log.prepare, 1);
        assert_eq!(log.apply, 0);
        assert_eq!(log.prepare_handoff, 0);
    }

    #[test]
    fn force_without_yes_does_not_authorize_deletion() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: true,
            protection: None,
            handoff_error: None,
        };
        // force is set but yes is not; confirmation is still required.
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: true,
                interactive: false,
            },
            None,
        );
        let err = res.unwrap_err();
        assert_eq!(err.code(), "confirmation_required");
        let log = spy.log.borrow();
        assert_eq!(log.apply, 0);
    }

    #[test]
    fn post_application_handoff_failure_reports_actual_state() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: false,
            protection: None,
            handoff_error: Some("clipboard unavailable"),
        };
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: false,
                interactive: false,
            },
            None,
        );
        let outcome = res.unwrap();
        match outcome {
            PlannedOutcome::AppliedWithHandoffError {
                output,
                handoff_error,
            } => {
                assert!(output.ok);
                assert_eq!(handoff_error.code(), "handoff_failed");
                assert!(
                    handoff_error
                        .message_text()
                        .contains("clipboard unavailable")
                );
            }
            other => panic!("expected handoff failure, got {other:?}"),
        }
        let log = spy.log.borrow();
        assert_eq!(log.prepare, 1);
        assert_eq!(log.apply, 1);
        assert_eq!(log.emit_handoff, 1);
    }

    #[test]
    fn planning_and_execution_use_the_same_data() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: false,
            protection: None,
            handoff_error: None,
        };
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: false,
                interactive: false,
            },
            None,
        );
        assert!(matches!(res.unwrap(), PlannedOutcome::Applied(_)));
        let log = spy.log.borrow();
        assert_eq!(log.applied_plan, Some("plan-1"));
    }

    #[test]
    fn no_confirmation_when_no_changes_require_it() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: false,
            protection: None,
            handoff_error: None,
        };
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: false,
                interactive: false,
            },
            None,
        );
        assert!(matches!(res.unwrap(), PlannedOutcome::Applied(_)));
        assert_eq!(spy.log.borrow().apply, 1);
    }

    #[test]
    fn non_tty_requires_explicit_authorization() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: true,
            protection: None,
            handoff_error: None,
        };
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: false,
                interactive: false,
            },
            None,
        );
        let err = res.unwrap_err();
        assert_eq!(err.code(), "confirmation_required");
        assert_eq!(spy.log.borrow().apply, 0);
    }

    #[test]
    fn choose_handoff_before_apply_and_emit_afterward() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: false,
            protection: None,
            handoff_error: None,
        };
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: false,
                force: false,
                interactive: false,
            },
            None,
        );
        assert!(matches!(res.unwrap(), PlannedOutcome::Applied(_)));
        let log = spy.log.borrow();
        assert_eq!(log.prepare_handoff, 1);
        assert_eq!(log.apply, 1);
        assert_eq!(log.emit_handoff, 1);
        // handoff was chosen before apply
        assert_eq!(log.handoff_seen_at_apply, Some(1));
    }

    #[test]
    fn protection_is_not_bypassed_by_force() {
        let spy = Spy {
            log: RefCell::new(Log::default()),
            needs_confirm: true,
            protection: Some("protected labels are never deleted"),
            handoff_error: None,
        };
        let (res, _) = run(
            &spy,
            Authorization {
                dry_run: false,
                yes: true,
                force: true,
                interactive: true,
            },
            Some(&mut |_, _| Ok(true)),
        );
        let err = res.unwrap_err();
        assert_eq!(err.code(), "protected");
        assert_eq!(spy.log.borrow().apply, 0);
    }
}
