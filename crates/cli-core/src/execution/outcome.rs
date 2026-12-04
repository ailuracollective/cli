use crate::error::CommandError;

/// The outcome of running a planned command through the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedOutcome<T, S = ()> {
    /// Dry-run/simulation: prepare ran, apply did not.
    Simulated(S),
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
