//! Minimal adoption lockfile (`.ailura/standards/manifest.lock`).
//!
//! Schema v1 records only schema-version, resolved module identifiers, and
//! source identity (immutable commit revision, plus exact resolved version for
//! release-channel adoptions). Deterministic representation: keys ordered
//! schema-version, modules, [source] with optional version before revision;
//! modules sorted lexicographically; no comments; LF; trailing newline.

use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::Error;

pub const PATH: &str = ".ailura/standards/manifest.lock";
pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lockfile {
    pub schema_version: i64,
    pub modules: Vec<String>,
    pub source: LockSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockSource {
    /// Exact resolved semantic version, without a constraint operator.
    /// Present for release-channel resolutions, absent for rolling.
    pub version: Option<String>,
    /// Exact immutable Git commit as 40 lowercase hexadecimal characters.
    pub revision: String,
}

impl Lockfile {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!("schema-version must be {SCHEMA_VERSION}"));
        }
        if self.modules.is_empty() {
            return Err("modules must be a non-empty array".to_string());
        }
        for m in &self.modules {
            if m.is_empty() {
                return Err("module identifier must not be empty".to_string());
            }
        }
        validate_revision(&self.source.revision)?;
        if let Some(v) = &self.source.version {
            validate_exact_version(v)?;
        }
        Ok(())
    }

    pub fn save(&self, root: &Path) -> Result<PathBuf, Error> {
        self.validate().map_err(|reason| Error::Config {
            path: root.join(PATH).display().to_string(),
            reason,
        })?;
        let path = root.join(PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = self.render();
        fs::write(&path, text)?;
        Ok(path)
    }

    pub fn render(&self) -> String {
        let mut doc = DocumentMut::new();
        doc.insert("schema-version", toml_edit::value(self.schema_version));

        let mut modules = self.modules.clone();
        modules.sort();
        modules.dedup();
        let mut modules_array = Array::new();
        for module in &modules {
            modules_array.push(module.as_str());
        }
        doc.insert("modules", Item::Value(Value::Array(modules_array)));

        let mut source = Table::new();
        if let Some(version) = &self.source.version {
            source.insert("version", toml_edit::value(version.as_str()));
        }
        source.insert("revision", toml_edit::value(self.source.revision.as_str()));
        doc.insert("source", Item::Table(source));

        // Deterministic: no comments, LF, trailing newline.
        let mut text = doc.to_string();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        // toml_edit uses LF by default on string output; normalize just in case.
        text.replace("\r\n", "\n")
    }
}

fn validate_revision(value: &str) -> Result<(), String> {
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

fn validate_exact_version(value: &str) -> Result<(), String> {
    // Exact resolved semver, no constraint operator.
    if value.starts_with('^')
        || value.starts_with('~')
        || value.starts_with('=')
        || value.starts_with('>')
        || value.starts_with('<')
    {
        return Err(format!(
            "source.version must be an exact resolved version without a constraint operator, got '{value}'"
        ));
    }
    // basic semver shape: major.minor.patch
    let core = value.split(['-', '+']).next().unwrap_or(value);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(format!(
            "source.version must be a semantic version, got '{value}'"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_deterministic_lock() {
        let lock = Lockfile {
            schema_version: 1,
            modules: vec!["z-module".to_string(), "a-module".to_string()],
            source: LockSource {
                version: Some("1.2.3".to_string()),
                revision: "0123456789abcdef0123456789abcdef01234567".to_string(),
            },
        };
        let text = lock.render();
        assert_eq!(
            text,
            "schema-version = 1\nmodules = [\"a-module\", \"z-module\"]\n\n[source]\nversion = \"1.2.3\"\nrevision = \"0123456789abcdef0123456789abcdef01234567\"\n"
        );
    }

    #[test]
    fn rolling_lock_omits_version() {
        let lock = Lockfile {
            schema_version: 1,
            modules: vec!["github-policy".to_string()],
            source: LockSource {
                version: None,
                revision: "89abcdef0123456789abcdef0123456789abcdef".to_string(),
            },
        };
        let text = lock.render();
        assert!(!text.contains("\nversion = "), "{text}");
        assert!(
            text.contains("revision = \"89abcdef0123456789abcdef0123456789abcdef\""),
            "{text}"
        );
    }
}
