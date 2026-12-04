use crate::Error;

use super::{
    AILURA_CUSTOM_MARKER, AILURA_MARKER, CaseMismatch, Label, LocalConfig, OverrideField,
    local_error, same_name,
};

/// Applies drops and overrides to core labels, then appends extensions.
///
/// The returned vector is the complete managed set used for deletion safety,
/// including core labels that are not selected by the default Ailura-only sync.
pub fn effective_labels(core: &[Label], local: &LocalConfig) -> Result<Vec<Label>, Error> {
    let mut managed = core.to_vec();
    managed.retain(|label| !local.drops.iter().any(|name| same_name(name, &label.name)));

    for change in &local.overrides {
        if !core
            .iter()
            .any(|label| same_name(&label.name, &change.name))
        {
            return Err(local_error(format!(
                "label-overrides references unknown core label '{}'",
                change.name
            )));
        }
        let Some(label) = managed
            .iter_mut()
            .find(|label| same_name(&label.name, &change.name))
        else {
            // An override for a deliberately dropped core label has no effect.
            continue;
        };
        match change.field {
            OverrideField::Color => label.color = change.value.clone(),
            OverrideField::Description => {
                label.description = with_marker(&change.value, AILURA_MARKER);
            }
        }
    }

    for extension in &local.extensions {
        if managed
            .iter()
            .any(|label| same_name(&label.name, &extension.name))
        {
            return Err(local_error(format!(
                "extension '{}' duplicates a core label",
                extension.name
            )));
        }
        let mut extension = extension.clone();
        extension.description = with_marker(&extension.description, AILURA_CUSTOM_MARKER);
        managed.push(extension);
    }

    Ok(managed)
}

fn with_marker(description: &str, marker: &str) -> String {
    if marker == AILURA_CUSTOM_MARKER {
        if description.contains(AILURA_CUSTOM_MARKER) {
            return description.to_string();
        }
        if description.contains(AILURA_MARKER) {
            return description.replace(AILURA_MARKER, AILURA_CUSTOM_MARKER);
        }
    } else if description.contains(AILURA_MARKER) {
        return description.to_string();
    }

    if description.is_empty() {
        marker.to_string()
    } else {
        format!("{marker} {description}")
    }
}

/// Reserved label families that repository extensions must not claim without
/// an explicit authorized deviation.
pub const RESERVED_FAMILIES: &[&str] = &[
    "type:",
    "status:",
    "complexity:",
    "scope:",
    "priority:",
    "ai:",
    "release:",
];

/// Detect collisions between canonical labels/reserved families and local config.
/// Returns human-readable collision/deviation reports.
pub fn detect_collisions(core: &[Label], local: &LocalConfig) -> Vec<String> {
    let mut issues = Vec::new();

    for ext in &local.extensions {
        if core.iter().any(|c| same_name(&c.name, &ext.name)) {
            issues.push(format!(
                "extension '{}' collides with a canonical label",
                ext.name
            ));
        }
        for family in RESERVED_FAMILIES {
            if ext
                .name
                .to_ascii_lowercase()
                .starts_with(&family.to_ascii_lowercase())
                && !core.iter().any(|c| same_name(&c.name, &ext.name))
            {
                // An extension in a reserved family that is not a canonical label
                // is a collision with the reserved family namespace.
                issues.push(format!(
                    "extension '{}' collides with reserved family '{}'",
                    ext.name,
                    family.trim_end_matches(':')
                ));
            }
        }
    }

    // Duplicate extension names (case-insensitive)
    for (i, ext) in local.extensions.iter().enumerate() {
        if local.extensions[..i]
            .iter()
            .any(|other| same_name(&other.name, &ext.name))
        {
            issues.push(format!("duplicate extension '{}'", ext.name));
        }
    }

    // Overrides must reference canonical labels
    for ov in &local.overrides {
        if !core.iter().any(|c| same_name(&c.name, &ov.name)) {
            issues.push(format!(
                "label-override references unknown canonical label '{}'",
                ov.name
            ));
        }
    }

    // Drops must reference canonical labels
    for drop in &local.drops {
        if !core.iter().any(|c| same_name(&c.name, drop)) {
            issues.push(format!(
                "drop references unknown canonical label '{}'",
                drop
            ));
        }
    }

    issues
}

/// Returns remote names outside the complete effective managed set.
pub fn unmanaged_label_names(remote: &[String], managed: &[Label]) -> Vec<String> {
    remote
        .iter()
        .filter(|name| !managed.iter().any(|label| same_name(&label.name, name)))
        .cloned()
        .collect()
}

pub fn case_mismatches(remote: &[String], managed: &[Label]) -> Vec<CaseMismatch> {
    let mut mismatches = Vec::new();
    for label in managed {
        if let Some(remote_name) = remote
            .iter()
            .find(|name| same_name(name, &label.name) && **name != label.name)
        {
            mismatches.push(CaseMismatch {
                remote: remote_name.clone(),
                canonical: label.name.clone(),
            });
        }
    }
    mismatches
}

#[cfg(test)]
mod tests {
    use super::{effective_labels, unmanaged_label_names};
    use crate::standard::labels::local::parse_local_config;
    use crate::standard::labels::{AILURA_CUSTOM_MARKER, Label};

    fn label(name: &str, description: &str) -> Label {
        Label {
            name: name.to_string(),
            color: "0E8A16".to_string(),
            description: description.to_string(),
        }
    }

    #[test]
    fn applies_overrides_and_drops_to_core_labels() {
        let core = vec![
            label("type:bug", "[Ailura] Bug."),
            label("type:legacy", "[Ailura] Legacy."),
        ];
        let config = parse_local_config(
            r#"
label-overrides:
  - name: type:bug
    field: color
    value: ABCDEF
  - name: type:bug
    field: description
    value: Custom bug description
drops:
  - name: type:legacy
    reason: unused
"#,
        )
        .expect("parse local config");

        let managed = effective_labels(&core, &config).expect("effective labels");

        assert_eq!(managed.len(), 1);
        assert_eq!(managed[0].name, "type:bug");
        assert_eq!(managed[0].color, "ABCDEF");
        assert_eq!(managed[0].description, "[Ailura] Custom bug description");
    }

    #[test]
    fn preserves_an_override_description_that_already_has_the_marker() {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let config = parse_local_config(
            "label-overrides:\n  - name: type:bug\n    field: description\n    value: '[Ailura] Custom bug.'\n",
        )
        .expect("parse local config");

        let managed = effective_labels(&core, &config).expect("effective labels");
        assert_eq!(managed[0].description, "[Ailura] Custom bug.");
    }

    #[test]
    fn preserves_the_custom_marker_on_core_description_overrides() {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let config = parse_local_config(
            "label-overrides:\n  - name: type:bug\n    field: description\n    value: '[Ailura][*] Custom bug.'\n",
        )
        .expect("parse local config");

        let managed = effective_labels(&core, &config).expect("effective labels");
        assert_eq!(managed[0].description, "[Ailura][*] Custom bug.");
    }

    #[test]
    fn normalizes_extensions_and_keeps_existing_markers() {
        let config = parse_local_config(
            r#"
extensions:
  - name: repo:ready
    color: 123ABC
    description: Ready for this repository
  - name: repo:marked
    color: 456DEF
    description: '[Ailura] Already marked'
"#,
        )
        .expect("parse local config");

        let managed = effective_labels(&[], &config).expect("effective labels");

        assert_eq!(
            managed[0].description,
            format!("{AILURA_CUSTOM_MARKER} Ready for this repository")
        );
        assert_eq!(managed[1].description, "[Ailura][*] Already marked");
    }

    #[test]
    fn rejects_overrides_for_labels_outside_the_core_manifest() {
        let config = parse_local_config(
            "label-overrides:\n  - name: repo:unknown\n    field: color\n    value: ABCDEF\n",
        )
        .expect("parse local config");

        let err = effective_labels(&[], &config).expect_err("unknown override must fail");
        assert!(err.to_string().contains("repo:unknown"), "{err}");
    }

    #[test]
    fn deletion_selection_uses_the_entire_effective_managed_set() {
        let core = vec![
            label("type:bug", "[Ailura] Bug."),
            label("legacy-core", "Core label without a marker"),
            label("type:dropped", "[Ailura] Dropped."),
        ];
        let config = parse_local_config(
            r#"
extensions:
  - name: repo:ready
    color: 123ABC
    description: Ready
drops:
  - name: type:dropped
    reason: unused
"#,
        )
        .expect("parse local config");
        let managed = effective_labels(&core, &config).expect("effective labels");
        let remote = vec![
            "type:bug".to_string(),
            "legacy-core".to_string(),
            "repo:ready".to_string(),
            "type:dropped".to_string(),
            "repository-only".to_string(),
        ];

        let unmanaged = unmanaged_label_names(&remote, &managed);

        assert_eq!(unmanaged, vec!["type:dropped", "repository-only"]);
    }

    #[test]
    fn local_names_match_core_labels_case_insensitively() {
        let core = vec![
            label("Type:Bug", "[Ailura] Bug."),
            label("Type:Legacy", "[Ailura] Legacy."),
        ];
        let config = parse_local_config(
            r#"
label-overrides:
  - name: type:bug
    field: color
    value: ABCDEF
drops:
  - name: TYPE:LEGACY
"#,
        )
        .expect("parse local config");

        let managed = effective_labels(&core, &config).expect("effective labels");

        assert_eq!(managed.len(), 1);
        assert_eq!(managed[0].name, "Type:Bug");
        assert_eq!(managed[0].color, "ABCDEF");
    }

    #[test]
    fn extension_duplicate_checks_and_deletion_matching_ignore_case() {
        let core = vec![label("Type:Bug", "[Ailura] Bug.")];
        let config = parse_local_config(
            "extensions:\n  - name: type:BUG\n    color: 123ABC\n    description: Ready\n",
        )
        .expect("parse local config");
        assert!(effective_labels(&core, &config).is_err());

        let managed = vec![label("Type:Bug", "[Ailura] Bug.")];
        let remote = vec!["type:bug".to_string(), "repository-only".to_string()];
        assert_eq!(
            unmanaged_label_names(&remote, &managed),
            vec!["repository-only"]
        );
    }

    #[test]
    fn upgrades_the_basic_extension_marker() {
        let config = parse_local_config(
            "extensions:\n  - name: repo:marked\n    color: 123ABC\n    description: '[Ailura] Already marked'\n",
        )
        .expect("parse local config");
        let managed = effective_labels(&[], &config).expect("effective labels");
        assert_eq!(managed[0].description, "[Ailura][*] Already marked");
    }
}
