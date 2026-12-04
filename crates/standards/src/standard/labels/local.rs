use serde::Deserialize;

use crate::Error;

use super::{Label, local_error, same_name};

/// Repository-specific changes to the standard's core label set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalConfig {
    pub extensions: Vec<Label>,
    pub overrides: Vec<LabelOverride>,
    pub drops: Vec<String>,
}

/// One `color` or `description` replacement for a core label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelOverride {
    pub name: String,
    pub field: OverrideField,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideField {
    Color,
    Description,
}

#[derive(Debug, Default, Deserialize)]
struct LocalConfigYaml {
    #[serde(default)]
    extensions: Vec<ExtensionYaml>,
    #[serde(default, rename = "label-overrides")]
    overrides: Vec<OverrideYaml>,
    #[serde(default)]
    drops: Vec<DropYaml>,
}

#[derive(Debug, Deserialize)]
struct ExtensionYaml {
    #[serde(deserialize_with = "yaml_string")]
    name: String,
    #[serde(deserialize_with = "yaml_string")]
    color: String,
    #[serde(deserialize_with = "yaml_string")]
    description: String,
}

#[derive(Debug, Deserialize)]
struct OverrideYaml {
    #[serde(deserialize_with = "yaml_string")]
    name: String,
    #[serde(deserialize_with = "yaml_string")]
    field: String,
    #[serde(deserialize_with = "yaml_string")]
    value: String,
}

#[derive(Debug, Deserialize)]
struct DropYaml {
    #[serde(deserialize_with = "yaml_string")]
    name: String,
}

/// Accept strings and numeric YAML scalars, but never silently coerce structured
/// values, booleans, or null into configuration fields.
fn yaml_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error as _;

    match serde_yaml_ng::Value::deserialize(deserializer)? {
        serde_yaml_ng::Value::String(value) => Ok(value),
        serde_yaml_ng::Value::Number(value) => Ok(value.to_string()),
        serde_yaml_ng::Value::Null => Ok(String::new()),
        _ => Err(D::Error::custom("expected a string scalar")),
    }
}

/// Parses and validates `.github/standards.local.yml` with a YAML parser.
///
/// Other top-level sections are ignored so this file can hold unrelated
/// repository customizations. Reasons and issue links are accepted but do not
/// affect label synchronization.
pub fn parse_local_config(text: &str) -> Result<LocalConfig, Error> {
    let raw: Option<LocalConfigYaml> =
        serde_yaml_ng::from_str(text).map_err(|err| local_error(format!("YAML error: {err}")))?;
    let raw = raw.unwrap_or_default();
    let mut config = LocalConfig::default();

    for (index, extension) in raw.extensions.into_iter().enumerate() {
        let context = format!("extensions[{}]", index + 1);
        let name = required_value(&extension.name, "name", &context)?;
        if config
            .extensions
            .iter()
            .any(|existing: &Label| same_name(&existing.name, &name))
        {
            return Err(local_error(format!("duplicate extension '{name}'")));
        }
        let color = valid_color(&extension.color, &context)?;
        let description = required_value(&extension.description, "description", &context)?;
        config.extensions.push(Label {
            name,
            color,
            description,
        });
    }

    for (index, change) in raw.overrides.into_iter().enumerate() {
        let context = format!("label-overrides[{}]", index + 1);
        let name = required_value(&change.name, "name", &context)?;
        let field_name = required_value(&change.field, "field", &context)?;
        let field = match field_name.as_str() {
            "color" => OverrideField::Color,
            "description" => OverrideField::Description,
            field => {
                return Err(local_error(format!(
                    "override for '{name}' has unsupported field '{field}'"
                )));
            }
        };
        if config
            .overrides
            .iter()
            .any(|existing| same_name(&existing.name, &name) && existing.field == field)
        {
            return Err(local_error(format!(
                "duplicate label-override for '{name}' field '{field_name}'"
            )));
        }
        let value = match field {
            OverrideField::Color => valid_color(&change.value, &context)?,
            OverrideField::Description => required_value(&change.value, "value", &context)?,
        };
        config.overrides.push(LabelOverride { name, field, value });
    }

    for (index, drop) in raw.drops.into_iter().enumerate() {
        let context = format!("drops[{}]", index + 1);
        config
            .drops
            .push(required_value(&drop.name, "name", &context)?);
    }

    Ok(config)
}

fn required_value(value: &str, field: &str, context: &str) -> Result<String, Error> {
    if value.trim().is_empty() {
        return Err(local_error(format!(
            "{context} has an empty required field '{field}'"
        )));
    }
    if field == "description" || field == "value" {
        Ok(value.to_string())
    } else {
        Ok(value.trim().to_string())
    }
}

fn valid_color(value: &str, context: &str) -> Result<String, Error> {
    let color = required_value(value, "color", context)?;
    if color.len() != 6 || !color.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(local_error(format!(
            "{context} has invalid hex color '{color}': expected exactly six hexadecimal digits"
        )));
    }
    Ok(color)
}

#[cfg(test)]
mod tests {
    use super::{LocalConfig, parse_local_config};

    #[test]
    fn parses_repository_label_customizations() {
        let local = r#"
# Repository customizations.
extensions:
  - name: "repo:ready"
    color: "123ABC"
    description: "Ready for this repository" # an inline comment

label-overrides:
  - name: "type:bug"
    field: color
    value: "ABCDEF"
    reason: "Repository palette"
  - name: "type:bug"
    field: description
    value: 'A # custom description'
    reason: "Repository wording"

drops:
  - name: "type:legacy"
    reason: "Not used here"
    issue: "https://github.com/acme/repo/issues/1"

unrelated-section:
  - name: ignored
"#;

        let config = parse_local_config(local).expect("parse local config");

        assert_eq!(config.extensions.len(), 1);
        assert_eq!(config.extensions[0].name, "repo:ready");
        assert_eq!(config.extensions[0].color, "123ABC");
        assert_eq!(
            config.extensions[0].description,
            "Ready for this repository"
        );
        assert_eq!(config.overrides.len(), 2);
        assert_eq!(config.overrides[0].name, "type:bug");
        assert_eq!(config.overrides[0].value, "ABCDEF");
        assert_eq!(config.overrides[1].value, "A # custom description");
        assert_eq!(config.drops, vec!["type:legacy"]);
    }

    #[test]
    fn an_empty_yaml_document_has_no_customizations() {
        assert_eq!(
            parse_local_config("").expect("empty YAML"),
            LocalConfig::default()
        );
    }

    #[test]
    fn duplicate_extensions_and_conflicting_overrides_are_rejected() {
        let duplicate_extension = parse_local_config(
            r#"
extensions:
  - name: repo:ready
    color: 123ABC
    description: Ready
  - name: REPO:READY
    color: 456DEF
    description: Also ready
"#,
        )
        .expect_err("duplicate extension must fail");
        assert!(
            duplicate_extension
                .to_string()
                .contains("duplicate extension 'REPO:READY'"),
            "{duplicate_extension}"
        );

        let duplicate_override = parse_local_config(
            r#"
label-overrides:
  - name: type:bug
    field: color
    value: ABCDEF
  - name: TYPE:BUG
    field: color
    value: 123456
"#,
        )
        .expect_err("duplicate override must fail");
        assert!(
            duplicate_override
                .to_string()
                .contains("duplicate label-override for 'TYPE:BUG' field 'color'"),
            "{duplicate_override}"
        );
    }

    #[test]
    fn local_colors_and_required_fields_are_validated() {
        let err = parse_local_config(
            "extensions:\n  - name: repo:ready\n    color: not-a-color\n    description: Ready\n",
        )
        .expect_err("invalid color must fail");
        assert!(err.to_string().contains("invalid hex color"), "{err}");

        let err = parse_local_config(
            "extensions:\n  - name: '  '\n    color: 123ABC\n    description: Ready\n",
        )
        .expect_err("empty name must fail");
        assert!(err.to_string().contains("name"), "{err}");
    }

    #[test]
    fn local_config_uses_real_yaml_semantics() {
        let config = parse_local_config(
            r#"
extensions:
  - name: repo:ready
    color: "123ABC"
    description: >-
      Ready for this
      repository
"#,
        )
        .expect("folded YAML scalar");

        assert_eq!(
            config.extensions[0].description,
            "Ready for this repository"
        );
    }
}
