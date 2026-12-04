use super::Error;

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

