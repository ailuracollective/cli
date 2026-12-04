use super::validation::FieldError;

/// Provenance of a resolved value: whether the user (or config) supplied it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    /// An explicit value was supplied (flag, env, or config).
    Explicit,
    /// No value was supplied; a default or prompt may apply.
    Absent,
}

/// A resolved value plus its provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedValue {
    pub value: Option<String>,
    pub provenance: Provenance,
    pub boolean: Option<bool>,
}

impl ResolvedValue {
    pub fn absent() -> Self {
        Self {
            value: None,
            provenance: Provenance::Absent,
            boolean: None,
        }
    }
    pub fn explicit(value: Option<String>) -> Self {
        Self {
            value,
            provenance: Provenance::Explicit,
            boolean: None,
        }
    }
}

/// Resolve a boolean field given explicit positive/negative flags and an optional
/// recorded value. Returns (value, provenance). Absence keeps the recorded value.
pub fn resolve_boolean(
    positive: bool,
    negative: bool,
    recorded: Option<bool>,
) -> Result<(Option<bool>, Provenance), FieldError> {
    if positive && negative {
        return Err(FieldError::Conflict { field: "boolean" });
    }
    if positive {
        return Ok((Some(true), Provenance::Explicit));
    }
    if negative {
        return Ok((Some(false), Provenance::Explicit));
    }
    Ok((recorded, Provenance::Absent))
}

/// Resolve a string decision by precedence:
/// explicit flag value > env/config value > default.
/// Returns (value, provenance). Absence means no explicit flag was given.
pub fn resolve_text(
    explicit: Option<String>,
    env_or_config: Option<String>,
    default: Option<String>,
) -> (Option<String>, Provenance) {
    if let Some(v) = explicit {
        return (Some(v), Provenance::Explicit);
    }
    if let Some(v) = env_or_config {
        return (Some(v), Provenance::Explicit);
    }
    (default, Provenance::Absent)
}

/// Resolve a boolean decision by precedence:
/// explicit positive/negative flag > env/config value > default.
pub fn resolve_bool_precedence(
    positive: bool,
    negative: bool,
    env_or_config: Option<bool>,
    default: Option<bool>,
) -> Result<(Option<bool>, Provenance), FieldError> {
    if positive && negative {
        return Err(FieldError::Conflict { field: "boolean" });
    }
    if positive {
        return Ok((Some(true), Provenance::Explicit));
    }
    if negative {
        return Ok((Some(false), Provenance::Explicit));
    }
    if let Some(v) = env_or_config {
        return Ok((Some(v), Provenance::Explicit));
    }
    Ok((default, Provenance::Absent))
}
