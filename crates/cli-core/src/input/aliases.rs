use std::fmt;

/// Reserved short flags that must never be reused by application aliases.
pub const RESERVED_SHORT: &[&str] = &["h", "V", "o", "i", "d", "y", "f", "v"];

/// Two-letter combined short flags are never treated as a single alias.
pub fn is_combined_short(token: &str) -> bool {
    token.starts_with('-') && !token.starts_with("--") && token.len() > 2
}

/// Validate that an alias does not collide with reserved or canonical names.
pub fn validate_alias(alias: &str, canonical: &[&str]) -> Result<(), AliasError> {
    if alias.is_empty() {
        return Err(AliasError::Empty);
    }
    let trimmed = alias.trim_start_matches('-');
    if RESERVED_SHORT.contains(&trimmed) {
        return Err(AliasError::Reserved(trimmed.to_string()));
    }
    if canonical.contains(&trimmed) {
        return Err(AliasError::Canonical(trimmed.to_string()));
    }
    if is_combined_short(alias) {
        return Err(AliasError::Combined(trimmed.to_string()));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasError {
    Empty,
    Reserved(String),
    Canonical(String),
    Combined(String),
}

impl fmt::Display for AliasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "alias must not be empty"),
            Self::Reserved(s) => write!(f, "alias '{s}' is reserved"),
            Self::Canonical(s) => write!(f, "alias '{s}' collides with a canonical name"),
            Self::Combined(s) => write!(f, "'-{s}' is not a single alias for two letters"),
        }
    }
}

impl std::error::Error for AliasError {}
