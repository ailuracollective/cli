use cli_core::{RegistrationError, Registry};

/// Registers the Factory command group. No command or listener is exposed yet.
pub fn register(_registry: &mut Registry) -> Result<(), RegistrationError> {
    Ok(())
}
