//! Centralized argument schema and resolution.
//!
//! A [`Field`] is the single source of truth for one decision: its identity,
//! type, CLI surface, default, required-ness, dependencies, validation, and
//! optional interactive prompt. Resolution applies one precedence order:
//! explicit flag > environment or config > editable default or prompt.

use std::fmt;

/// Provenance of a resolved value: whether the user (or config) supplied it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    /// An explicit value was supplied (flag, env, or config).
    Explicit,
    /// No value was supplied; a default or prompt may apply.
    Absent,
}

/// The kind of a field. Determines parsing and prompting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldType {
    Text,
    Boolean,
    Integer,
    Path,
    Secret,
    Select,
    Multiselect,
}

/// A single decision's schema. Built fluently.
#[derive(Debug, Clone)]
pub struct Field {
    pub id: &'static str,
    pub field_type: FieldType,
    pub description: &'static str,
    pub flag: Option<&'static str>,
    pub positional: bool,
    pub alias: Option<&'static str>,
    pub default: Option<String>,
    pub required: bool,
    pub depends_on: &'static [&'static str],
    pub sensitive: bool,
    pub prompt: Option<&'static str>,
    pub negative_flag: Option<&'static str>,
}

impl Field {
    pub fn text(id: &'static str) -> Self {
        Self::new(id, FieldType::Text)
    }
    pub fn boolean(id: &'static str) -> Self {
        Self::new(id, FieldType::Boolean)
    }
    pub fn integer(id: &'static str) -> Self {
        Self::new(id, FieldType::Integer)
    }
    pub fn path(id: &'static str) -> Self {
        Self::new(id, FieldType::Path)
    }
    pub fn secret(id: &'static str) -> Self {
        Self {
            sensitive: true,
            ..Self::new(id, FieldType::Secret)
        }
    }
    pub fn select(id: &'static str) -> Self {
        Self::new(id, FieldType::Select)
    }
    pub fn multiselect(id: &'static str) -> Self {
        Self::new(id, FieldType::Multiselect)
    }

    fn new(id: &'static str, field_type: FieldType) -> Self {
        Self {
            id,
            field_type,
            description: "",
            flag: None,
            positional: false,
            alias: None,
            default: None,
            required: false,
            depends_on: &[],
            sensitive: false,
            prompt: None,
            negative_flag: None,
        }
    }

    pub fn description(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }
    pub fn flag(mut self, flag: &'static str) -> Self {
        self.flag = Some(flag);
        self
    }
    pub fn positional(mut self) -> Self {
        self.positional = true;
        self
    }
    pub fn alias(mut self, alias: &'static str) -> Self {
        self.alias = Some(alias);
        self
    }
    pub fn default(mut self, default: impl Into<String>) -> Self {
        self.default = Some(default.into());
        self
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn depends_on(mut self, deps: &'static [&'static str]) -> Self {
        self.depends_on = deps;
        self
    }
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }
    pub fn prompt(mut self, prompt: &'static str) -> Self {
        self.prompt = Some(prompt);
        self
    }
    pub fn negative_flag(mut self, flag: &'static str) -> Self {
        self.negative_flag = Some(flag);
        self
    }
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
    // absence
    Ok((recorded, Provenance::Absent))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldError {
    Conflict { field: &'static str },
    Missing { field: &'static str },
    Validation { field: &'static str, reason: String },
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { field } => write!(f, "conflicting values for '{field}'"),
            Self::Missing { field } => write!(f, "missing required field '{field}'"),
            Self::Validation { field, reason } => {
                write!(f, "invalid value for '{field}': {reason}")
            }
        }
    }
}

impl std::error::Error for FieldError {}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boolean_positive_and_negative_conflict() {
        let err = resolve_boolean(true, true, None).unwrap_err();
        assert!(matches!(err, FieldError::Conflict { .. }));
    }

    #[test]
    fn negative_flag_yields_false() {
        let (v, p) = resolve_boolean(false, true, Some(true)).unwrap();
        assert_eq!(v, Some(false));
        assert_eq!(p, Provenance::Explicit);
    }

    #[test]
    fn absence_preserves_recorded() {
        let (v, p) = resolve_boolean(false, false, Some(true)).unwrap();
        assert_eq!(v, Some(true));
        assert_eq!(p, Provenance::Absent);
    }

    #[test]
    fn reserved_alias_rejected() {
        assert!(validate_alias("-i", &[]).is_err());
        assert!(validate_alias("i", &[]).is_err());
    }

    #[test]
    fn combined_short_rejected() {
        assert!(validate_alias("-xy", &[]).is_err());
    }

    #[test]
    fn collision_with_canonical_rejected() {
        assert!(validate_alias("deploy", &["deploy"]).is_err());
    }

    #[test]
    fn field_builder_example() {
        let f = Field::boolean("deploy")
            .flag("deploy")
            .negative_flag("no-deploy")
            .prompt("Does this repository deploy?");
        assert_eq!(f.id, "deploy");
        assert_eq!(f.negative_flag, Some("no-deploy"));
    }

    #[test]
    fn secret_field_is_sensitive() {
        let f = Field::secret("token").prompt("Token?");
        assert!(f.sensitive);
        assert_eq!(f.field_type, FieldType::Secret);
    }

    #[test]
    fn alias_collision_with_reserved_v() {
        let err = validate_alias("-v", &[]).unwrap_err();
        assert!(matches!(err, AliasError::Reserved(_)));
    }

    #[test]
    fn precedence_flag_over_config_over_default() {
        let (v, p) = resolve_text(
            Some("flag".into()),
            Some("config".into()),
            Some("def".into()),
        );
        assert_eq!(v.as_deref(), Some("flag"));
        assert_eq!(p, Provenance::Explicit);
        let (v, p) = resolve_text(None, Some("config".into()), Some("def".into()));
        assert_eq!(v.as_deref(), Some("config"));
        assert_eq!(p, Provenance::Explicit);
        let (v, p) = resolve_text(None, None, Some("def".into()));
        assert_eq!(v.as_deref(), Some("def"));
        assert_eq!(p, Provenance::Absent);
    }

    #[test]
    fn bool_precedence_conflict_and_absence() {
        let err = resolve_bool_precedence(true, true, Some(false), Some(false)).unwrap_err();
        assert!(matches!(err, FieldError::Conflict { .. }));
        let (v, p) = resolve_bool_precedence(false, false, Some(true), Some(false)).unwrap();
        assert_eq!(v, Some(true));
        assert_eq!(p, Provenance::Explicit);
        let (v, p) = resolve_bool_precedence(false, false, None, Some(false)).unwrap();
        assert_eq!(v, Some(false));
        assert_eq!(p, Provenance::Absent);
    }
}
