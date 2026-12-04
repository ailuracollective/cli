use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use ailura_core::{RegistrationError, Registry};

/// Entry point shared by every binary.
pub fn run() -> ExitCode {
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    run_with(std::env::args_os(), &mut stdout, &mut stderr)
}

/// Testable entry point shared by every binary.
pub fn run_with<I, T>(args: I, stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match registry() {
        Ok(registry) => ailura_core::run_with_registry(&registry, args, stdout, stderr),
        Err(err) => {
            let _ = writeln!(stderr, "error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Builds the CLI registry. This is the composition root.
pub fn registry() -> Result<Registry, RegistrationError> {
    let mut registry = Registry::new(
        "ailura",
        env!("CARGO_PKG_VERSION"),
        "Ailura command line interface.",
    );
    registry.register(ailura_core::commands::greet::Greet)?;

    #[cfg(feature = "standards")]
    register_standards(&mut registry)?;

    Ok(registry)
}

#[cfg(feature = "standards")]
fn register_standards(registry: &mut Registry) -> Result<(), RegistrationError> {
    use ailura_core::{CommandContext, CommandError, CommandMetadata, OutputFormat};
    use clap::{ArgMatches, Args, FromArgMatches};

    let metadata = CommandMetadata::new(
        "standards",
        "Inspect the GitHub standard used across ailuracollective repositories.",
    );
    let command = standards::Group::augment_args(clap::Command::new("standards"))
        .disable_help_subcommand(true)
        .subcommand_required(true)
        .arg_required_else_help(true);

    fn handler(matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> Result<(), CommandError> {
        let group = standards::Group::from_arg_matches(matches)
            .map_err(|err| CommandError::invalid_usage(err.to_string()))?;

        // Validate output format per standards subcommand.
        let supported: &[OutputFormat] = match &group.command {
            standards::Subcommand::Show { .. } => {
                &[OutputFormat::Human, OutputFormat::Json, OutputFormat::Raw]
            }
            _ => &[OutputFormat::Human, OutputFormat::Json],
        };
        if !supported.contains(&ctx.format) {
            return Err(CommandError::invalid_usage(format!(
                "output format '{}' is not supported by 'show' in this context",
                ctx.format.as_str()
            )));
        }

        let mut run_ctx = standards::RunContext {
            stdout: ctx.stdout,
            stderr: ctx.stderr,
            format: ctx.format,
            verbose: ctx.verbose,
        };
        standards::execute(&group, &mut run_ctx).map_err(|e| e.to_command_error())
    }

    registry.register_raw_with_formats(
        metadata,
        command,
        &[OutputFormat::Human, OutputFormat::Json, OutputFormat::Raw],
        handler,
    )?;
    Ok(())
}
