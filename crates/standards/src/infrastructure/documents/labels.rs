use serde::Deserialize;
use toml_edit::DocumentMut;

use crate::application::labels::Error;

use crate::application::labels::Label;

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
    snapshot: &crate::infrastructure::cache::snapshot_files::Snapshot,
) -> Result<Vec<Label>, Error> {
    let toml_path = ".ailura/standards/labels.toml";
    let text = snapshot.read(toml_path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::LabelManifest {
                reason: format!("not found: {toml_path}"),
            }
        } else if e.kind() == std::io::ErrorKind::InvalidData {
            Error::LabelManifest {
                reason: format!("not utf-8: {toml_path}"),
            }
        } else {
            Error::Io(e)
        }
    })?;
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

pub struct YamlLabels;
impl crate::application::label_composition::LabelCodec for YamlLabels {
    fn parse(&self, text: &str) -> Result<Vec<Label>, crate::Error> {
        Ok(parse_manifest(text)?)
    }

    fn render(&self, labels: &[Label]) -> String {
        render_yaml(labels)
    }
}
