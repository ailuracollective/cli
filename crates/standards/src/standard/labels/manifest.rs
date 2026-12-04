use serde::Deserialize;
use toml_edit::DocumentMut;

use crate::Error;

use super::Label;

/// One entry of the standard's `labels.yml` manifest.
///
/// Every field is optional here so this module can report which field is
/// missing instead of surfacing a generic deserializer error.
#[derive(Debug, Deserialize)]
struct ManifestEntry {
    name: Option<String>,
    color: Option<String>,
    description: Option<String>,
}

/// Parses labels from the standard's YAML `labels.yml` manifest.
pub fn parse_manifest(text: &str) -> Result<Vec<Label>, Error> {
    let raw: Option<Vec<ManifestEntry>> =
        serde_yaml_ng::from_str(text).map_err(|err| Error::LabelManifest {
            reason: format!("YAML error: {err}"),
        })?;

    parse_entries(raw.unwrap_or_default(), "a label entry")
}

/// Parses labels from the standard's TOML `labels.toml` manifest.
///
/// Expected shape:
/// ```toml
/// [[labels]]
/// name = "type:bug"
/// color = "D73A4A"
/// description = "[Ailura] Something is not working as expected."
/// ```
pub fn parse_toml_manifest(text: &str) -> Result<Vec<Label>, Error> {
    let doc: DocumentMut = text.parse().map_err(|err| Error::LabelManifest {
        reason: format!("TOML error: {err}"),
    })?;

    let Some(item) = doc.get("labels") else {
        return Ok(Vec::new());
    };

    let tables = item
        .as_array_of_tables()
        .ok_or_else(|| Error::LabelManifest {
            reason: "labels.toml: `labels` must be an array of tables ([[labels]])".to_string(),
        })?;

    let mut labels = Vec::new();
    for table in tables.iter() {
        let name = table
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| Error::LabelManifest {
                reason: "labels.toml: a label entry has no name".to_string(),
            })?;
        let color =
            table
                .get("color")
                .and_then(|v| v.as_str())
                .ok_or_else(|| Error::LabelManifest {
                    reason: format!("labels.toml: label '{name}' is missing a color"),
                })?;
        let description = table
            .get("description")
            .and_then(|v| v.as_str())
            .ok_or_else(|| Error::LabelManifest {
                reason: format!("labels.toml: label '{name}' is missing a description"),
            })?;
        labels.push(Label {
            name: name.to_string(),
            color: color.to_string(),
            description: description.to_string(),
        });
    }
    Ok(labels)
}

/// Read canonical labels from the selected Standards revision.
pub fn load_canonical_labels(
    snapshot: &crate::version::snapshot::Snapshot,
) -> Result<Vec<Label>, Error> {
    let toml_path = ".ailura/standards/labels.toml";
    let text = snapshot.read(toml_path)?;
    parse_toml_manifest(&text)
}

/// Render labels as consolidated `.github/labels.yml`.
pub fn render_yaml(labels: &[Label]) -> String {
    let mut out = String::new();
    for (i, label) in labels.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "- name: \"{}\"\n  color: \"{}\"\n  description: \"{}\"\n",
            yaml_escape(&label.name),
            yaml_escape(&label.color),
            yaml_escape(&label.description),
        ));
    }
    out
}

fn yaml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn parse_entries(raw: Vec<ManifestEntry>, context: &str) -> Result<Vec<Label>, Error> {
    let mut labels = Vec::new();
    for entry in raw {
        let name = entry
            .name
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| Error::LabelManifest {
                reason: format!("{context} has no name"),
            })?;
        let color = entry.color.ok_or_else(|| Error::LabelManifest {
            reason: format!("label '{name}' is missing a color"),
        })?;
        let description = entry.description.ok_or_else(|| Error::LabelManifest {
            reason: format!("label '{name}' is missing a description"),
        })?;

        labels.push(Label {
            name,
            color,
            description,
        });
    }
    Ok(labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_standard_manifest_shape() {
        let manifest = r#"
# comment
- name: "type:bug"
  color: "D73A4A"
  description: "[Ailura] Something is not working as expected."

- name: "ai:trigger"
  color: "0E8A16"
  description: "[Ailura] Trigger AI factory agent."
"#;

        let labels = parse_manifest(manifest).expect("parse");

        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].name, "type:bug");
        assert_eq!(labels[0].color, "D73A4A");
        assert_eq!(
            labels[0].description,
            "[Ailura] Something is not working as expected."
        );
        assert_eq!(labels[1].name, "ai:trigger");
    }

    #[test]
    fn parses_toml_labels() {
        let manifest = r#"
[[labels]]
name = "type:bug"
color = "D73A4A"
description = "[Ailura] Something is not working as expected."
"#;
        let labels = parse_toml_manifest(manifest).expect("parse");
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].name, "type:bug");
    }

    #[test]
    fn renders_yaml() {
        let labels = vec![Label {
            name: "type:bug".to_string(),
            color: "D73A4A".to_string(),
            description: "[Ailura] Bug".to_string(),
        }];
        let yaml = render_yaml(&labels);
        assert!(yaml.contains("- name: \"type:bug\""));
        assert!(yaml.contains("color: \"D73A4A\""));
    }

    #[test]
    fn parses_unquoted_scalars_and_inline_comments() {
        let manifest =
            "- name: type:bug\n  color: D73A4A\n  description: Ailura bug. # inline comment\n";
        let labels = parse_manifest(manifest).expect("parse");
        assert_eq!(labels[0].name, "type:bug");
        assert_eq!(labels[0].color, "D73A4A");
        assert_eq!(labels[0].description, "Ailura bug.");
    }

    #[test]
    fn rejects_a_label_missing_required_fields() {
        let manifest = r#"
- name: "type:bug"
  color: "D73A4A"
"#;

        let err = parse_manifest(manifest).expect_err("must fail");
        assert!(err.to_string().contains("missing a description"), "{err}");
    }

    #[test]
    fn an_empty_document_has_no_labels() {
        assert!(parse_manifest("").expect("empty document").is_empty());
    }

    #[test]
    fn rejects_invalid_yaml() {
        let err = parse_manifest("- name: [unterminated\n").expect_err("must fail");
        assert!(err.to_string().contains("YAML error"), "{err}");
    }
}
