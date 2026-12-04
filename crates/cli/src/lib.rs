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
    use ailura_core::{CommandContext, CommandError, CommandMetadata};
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
        struct W<'a>(&'a mut dyn std::io::Write);
        impl std::io::Write for W<'_> {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.write(buf)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.0.flush()
            }
        }

        let group = standards::Group::from_arg_matches(matches)
            .map_err(|err| CommandError::message(err.to_string()))?;
        let mut out = W(ctx.stdout);
        let mut err_out = W(ctx.stderr);
        let code = standards::run(group, &mut out, &mut err_out);
        if code == std::process::ExitCode::SUCCESS {
            Ok(())
        } else {
            // standards::run already wrote the error to stderr.
            Err(CommandError::reported())
        }
    }

    registry.register_raw(metadata, command, handler)?;
    Ok(())
}
