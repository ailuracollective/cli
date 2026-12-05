//! Pure lockfile model and validation.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockSource {
    /// Exact resolved semantic version, without a constraint operator.
    /// Present for release-channel resolutions, absent for rolling.
    pub version: Option<String>,
    /// Exact immutable Git commit as 40 lowercase hexadecimal characters.
    pub revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lockfile {
    pub schema_version: i64,
    pub modules: Vec<String>,
    pub source: LockSource,
}

pub const SCHEMA_VERSION: i64 = 1;

pub fn validate_revision(value: &str) -> Result<(), String> {
    if value.len() != 40
        || !value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(format!(
            "source.revision must be exactly 40 lowercase hexadecimal characters, got '{value}'"
        ));
    }
    Ok(())
}

pub fn validate_lockfile(lock: &Lockfile) -> Result<(), String> {
    if lock.schema_version != SCHEMA_VERSION {
        return Err(format!("schema-version must be {SCHEMA_VERSION}"));
    }
    if lock.modules.is_empty() {
        return Err("modules must be a non-empty array".to_string());
    }
    for m in &lock.modules {
        if m.is_empty() {
            return Err("module identifier must not be empty".to_string());
        }
    }
    validate_revision(&lock.source.revision)?;
    if let Some(v) = &lock.source.version {
        crate::domain::version_policy::validate_exact_version(v)?;
    }
    Ok(())
}

/// Repository-relative path to the completed adoption lockfile.
pub const PATH: &str = ".ailura/standards/manifest.lock";
