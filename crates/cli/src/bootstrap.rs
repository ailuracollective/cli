use ailura_core::{RegistrationError, Registry};

use crate::commands::version::Version;

/// Builds the CLI registry. This is the composition root.
pub fn registry() -> Result<Registry, RegistrationError> {
    let mut registry = Registry::new(
        "ailura",
        env!("CARGO_PKG_VERSION"),
        "Ailura command line interface.",
    );
    registry.register(Version)?;

    #[cfg(feature = "standards")]
    standards::register(&mut registry)?;

    Ok(registry)
}
