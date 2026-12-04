use crate::error::CommandError;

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
