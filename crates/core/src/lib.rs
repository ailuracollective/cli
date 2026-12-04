pub mod commands;
pub mod content;
pub mod planned;
pub mod runtime;

pub use content::{archive, snapshot, source};
pub use runtime::{args, command, output, prompt};

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

pub use runtime::args::{
    AliasError, Field, FieldError, FieldType, Provenance, RESERVED_SHORT, ResolvedValue,
    is_combined_short, resolve_bool_precedence, resolve_boolean, resolve_text, validate_alias,
};
pub use runtime::command::{
    Clipboard, Command, CommandContext, CommandError, CommandMetadata, CommandResult, Group,
    RegistrationError, Registry, Services,
};
pub use runtime::output::{ErrorBody, ErrorEnvelope, OutputFormat, RenderOutput};
pub use runtime::prompt::{
    InquirePrompter, InteractionMode, PromptError, Prompter, is_tty, resolve_mode,
};

pub use planned::{
    Authorization, Plan, PlannedCapabilities, PlannedCommand, PlannedOutcome, run_planned,
};

/// Entry point shared by every binary in `crates/cli`.
pub fn run() -> ExitCode {
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    run_with(std::env::args_os(), &mut stdout, &mut stderr)
}

/// Same as [`run`], with injected arguments and output streams so it stays testable.
pub fn run_with<I, T>(args: I, stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let registry = builtin_registry().expect("built-in commands must register");
    run_with_registry(&registry, args, stdout, stderr)
}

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

/// Builds the minimal built-in registry (version only).
pub fn builtin_registry() -> Result<Registry, RegistrationError> {
    let mut registry = Registry::new(
        "ailura",
        env!("CARGO_PKG_VERSION"),
        "Ailura command line interface.",
    );
    registry.register(commands::version::Version {
        name: "ailura",
        version: env!("CARGO_PKG_VERSION"),
    })?;
    Ok(registry)
}
