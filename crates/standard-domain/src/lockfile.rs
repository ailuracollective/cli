//! Adoption lockfile (`.ailura/standards/manifest.lock`).
//!
//! Pure model/validation lives in `crate::domain::lockfile`; this module keeps
//! deterministic TOML rendering and filesystem persistence.

use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::Error;

pub use crate::domain::lockfile::{LockSource, Lockfile, SCHEMA_VERSION};

pub const PATH: &str = ".ailura/standards/manifest.lock";

impl Lockfile {
    pub fn validate(&self) -> Result<(), String> {
        crate::domain::lockfile::validate_lockfile(self)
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

        let mut text = doc.to_string();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.replace("\r\n", "\n")
    }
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
