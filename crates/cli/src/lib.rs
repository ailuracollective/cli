mod version;

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use cli_core::{RegistrationError, Registry};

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
        Ok(registry) => cli_core::run_with_registry(&registry, args, stdout, stderr),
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
    registry.register(version::Version {
        name: "ailura",
        version: env!("CARGO_PKG_VERSION"),
    })?;

    #[cfg(feature = "standards")]
    standards::register(&mut registry)?;

    Ok(registry)
}
