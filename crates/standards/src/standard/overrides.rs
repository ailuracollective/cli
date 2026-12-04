//! Repository overrides (`.ailura/standards/overrides.toml`).
//!
//! This module preserves label customization semantics used by
//! sync/composition (extensions, label-overrides, drops) in the new TOML
//! location. Legacy `.github/standards.local.yml` is migrated by the engine,
//! not loaded as an active runtime source.

use std::fs;
use std::path::Path;

use toml_edit::{DocumentMut, Item};

use crate::Error;
use crate::standard::labels::{Label, LocalConfig, OverrideField};

/// New declarative overrides path.
pub const PATH: &str = ".ailura/standards/overrides.toml";
/// Legacy customization path.
pub const LEGACY_PATH: &str = ".github/standards.local.yml";

/// Loaded overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadedOverrides {
    pub config: LocalConfig,
}

/// Load overrides from the new TOML file.
pub fn load(root: &Path) -> Result<LoadedOverrides, Error> {
    let new_path = root.join(PATH);
    if new_path.is_file() {
        let text = fs::read_to_string(&new_path)?;
        let config = parse_toml_overrides(&text).map_err(|reason| Error::LabelLocal { reason })?;
        return Ok(LoadedOverrides { config });
    }
    Ok(LoadedOverrides::default())
}

/// Parse the new TOML overrides format into the existing LocalConfig shape.
pub fn parse_toml_overrides(text: &str) -> Result<LocalConfig, String> {
    let doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| format!("TOML error: {e}"))?;
    let mut config = LocalConfig::default();

    if let Some(item) = doc.get("extensions") {
        let arr = item
            .as_array_of_tables()
            .ok_or_else(|| "extensions must be an array of tables ([[extensions]])".to_string())?;
        for (index, table) in arr.iter().enumerate() {
            let ctx = format!("extensions[{}]", index + 1);
            let name = required_table_str(table, "name", &ctx)?;
            let color = required_table_str(table, "color", &ctx)?;
            let description = required_table_str(table, "description", &ctx)?;
            validate_color(&color, &ctx)?;
            if config.extensions.iter().any(|e| same_name(&e.name, &name)) {
                return Err(format!("duplicate extension '{name}'"));
            }
            config.extensions.push(Label {
                name,
                color,
                description,
            });
        }
    }

    if let Some(item) = doc.get("label-overrides") {
        let arr = item.as_array_of_tables().ok_or_else(|| {
            "label-overrides must be an array of tables ([[label-overrides]])".to_string()
        })?;
        for (index, table) in arr.iter().enumerate() {
            let ctx = format!("label-overrides[{}]", index + 1);
            let name = required_table_str(table, "name", &ctx)?;
            let field_name = required_table_str(table, "field", &ctx)?;
            let field = match field_name.as_str() {
                "color" => OverrideField::Color,
                "description" => OverrideField::Description,
                other => {
                    return Err(format!(
                        "override for '{name}' has unsupported field '{other}'"
                    ));
                }
            };
            if config
                .overrides
                .iter()
                .any(|o| same_name(&o.name, &name) && o.field == field)
            {
                return Err(format!(
                    "duplicate label-override for '{name}' field '{field_name}'"
                ));
            }
            let value = required_table_str(table, "value", &ctx)?;
            let value = match field {
                OverrideField::Color => {
                    validate_color(&value, &ctx)?;
                    value
                }
                OverrideField::Description => value,
            };
            config
                .overrides
                .push(crate::standard::labels::LabelOverride { name, field, value });
        }
    }

    if let Some(item) = doc.get("drops") {
        let arr = item
            .as_array_of_tables()
            .ok_or_else(|| "drops must be an array of tables ([[drops]])".to_string())?;
        for (index, table) in arr.iter().enumerate() {
            let ctx = format!("drops[{}]", index + 1);
            let name = required_table_str(table, "name", &ctx)?;
            config.drops.push(name);
        }
    }

    Ok(config)
}

/// Render a LocalConfig as the new TOML overrides format.
pub fn render_toml(config: &LocalConfig) -> String {
    let mut doc = DocumentMut::new();
    // keep a stable, clear format
    if !config.extensions.is_empty() {
        let mut arr = toml_edit::ArrayOfTables::new();
        for ext in &config.extensions {
            let mut t = toml_edit::Table::new();
            t.insert("name", toml_edit::value(ext.name.as_str()));
            t.insert("color", toml_edit::value(ext.color.as_str()));
            t.insert("description", toml_edit::value(ext.description.as_str()));
            arr.push(t);
        }
        doc.insert("extensions", Item::ArrayOfTables(arr));
    }
    if !config.overrides.is_empty() {
        let mut arr = toml_edit::ArrayOfTables::new();
        for ov in &config.overrides {
            let mut t = toml_edit::Table::new();
            t.insert("name", toml_edit::value(ov.name.as_str()));
            let field = match ov.field {
                OverrideField::Color => "color",
                OverrideField::Description => "description",
            };
            t.insert("field", toml_edit::value(field));
            t.insert("value", toml_edit::value(ov.value.as_str()));
            arr.push(t);
        }
        doc.insert("label-overrides", Item::ArrayOfTables(arr));
    }
    if !config.drops.is_empty() {
        let mut arr = toml_edit::ArrayOfTables::new();
        for drop in &config.drops {
            let mut t = toml_edit::Table::new();
            t.insert("name", toml_edit::value(drop.as_str()));
            arr.push(t);
        }
        doc.insert("drops", Item::ArrayOfTables(arr));
    }
    let mut text = doc.to_string();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Write overrides in new TOML format.
pub fn save(root: &Path, config: &LocalConfig) -> Result<std::path::PathBuf, Error> {
    let path = root.join(PATH);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, render_toml(config))?;
    Ok(path)
}

fn required_table_str(table: &toml_edit::Table, key: &str, ctx: &str) -> Result<String, String> {
    let value = table
        .get(key)
        .and_then(Item::as_str)
        .ok_or_else(|| format!("{ctx} is missing required field '{key}'"))?;
    if key == "description" || key == "value" {
        if value.trim().is_empty() {
            return Err(format!("{ctx} has an empty required field '{key}'"));
        }
        Ok(value.to_string())
    } else {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(format!("{ctx} has an empty required field '{key}'"));
        }
        Ok(trimmed.to_string())
    }
}

fn validate_color(value: &str, ctx: &str) -> Result<(), String> {
    if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "{ctx} has invalid hex color '{value}': expected exactly six hexadecimal digits"
        ));
    }
    Ok(())
}

fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toml_overrides() {
        let text = r#"
[[extensions]]
name = "repo:ready"
color = "123ABC"
description = "Ready"

[[label-overrides]]
name = "type:bug"
field = "color"
value = "ABCDEF"

[[drops]]
name = "type:legacy"
"#;
        let config = parse_toml_overrides(text).unwrap();
        assert_eq!(config.extensions.len(), 1);
        assert_eq!(config.overrides.len(), 1);
        assert_eq!(config.drops, vec!["type:legacy"]);
    }
}
