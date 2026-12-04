use serde::Deserialize;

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

/// Parses labels from the standard's `labels.yml` manifest.
///
/// The file is plain YAML: a sequence of maps with `name`, `color`, and
/// `description` string fields, using the same parser as the repository-local
/// customization file. The published manifest quotes every color and
/// description, so strict YAML is the expected input.
pub fn parse_manifest(text: &str) -> Result<Vec<Label>, Error> {
    let raw: Option<Vec<ManifestEntry>> =
        serde_yaml_ng::from_str(text).map_err(|err| Error::LabelManifest {
            reason: format!("YAML error: {err}"),
        })?;

    let mut labels = Vec::new();
    for entry in raw.unwrap_or_default() {
        let name = entry
            .name
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| Error::LabelManifest {
                reason: "a label entry has no name".to_string(),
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
    use super::parse_manifest;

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
