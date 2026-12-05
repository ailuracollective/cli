use cli_core::{RegistrationError, Registry};

/// Builds the CLI registry. This is the composition root.
pub fn registry() -> Result<Registry, RegistrationError> {
    let mut registry = Registry::new(
        "ailura",
        env!("CARGO_PKG_VERSION"),
        "Ailura command line interface.",
    );
    registry.register(crate::commands::version::Version {
        name: "ailura",
        version: env!("CARGO_PKG_VERSION"),
    })?;

    #[cfg(feature = "factory")]
    factory_daemon::register(&mut registry)?;

    #[cfg(feature = "standards")]
    standards::register(&mut registry)?;

    Ok(registry)
}
