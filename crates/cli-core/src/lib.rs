pub mod adapters;
pub mod command;
/// Temporary: survives until infrastructure migration (#21/#23). Do not expand.
pub mod content;
pub mod error;
pub mod execution;
pub mod input;
pub mod interaction;
pub mod output;
pub mod registry;

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

// Deliberate framework API exports.
pub use adapters::inquire::InquirePrompter;
pub use command::{
    Clipboard, Command, CommandContext, CommandMetadata, PlannedCapabilities, Services,
};
pub use error::{CommandError, CommandResult};
pub use execution::{
    Authorization, Plan, PlannedCommand, PlannedOutcome, cancelled, confirmation_required,
    run_planned,
};
pub use input::{
    AliasError, Field, FieldError, FieldType, Provenance, RESERVED_SHORT, ResolvedValue,
    is_combined_short, resolve_bool_precedence, resolve_boolean, resolve_text, validate_alias,
};
pub use interaction::{InteractionMode, PromptError, Prompter, is_tty, resolve_mode};
pub use output::{ErrorBody, ErrorEnvelope, OutputFormat, RenderOutput};
pub use registry::{Group, RegistrationError, Registry};

/// Runs a pre-built registry. This is the composition-root entrypoint.
pub fn run_with_registry<I, T>(
    registry: &Registry,
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    registry.run(args, stdout, stderr)
}
