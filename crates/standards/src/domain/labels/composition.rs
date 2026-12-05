use crate::domain::overrides::{Label, LocalConfig, OverrideField};

pub const AILURA_MARKER: &str = "[Ailura]";
pub const AILURA_CUSTOM_MARKER: &str = "[Ailura][*]";

pub const RESERVED_FAMILIES: &[&str] = &[
    "type:",
    "status:",
    "complexity:",
    "scope:",
    "priority:",
    "ai:",
    "release:",
];

pub fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

pub fn effective_labels(core: &[Label], local: &LocalConfig) -> Result<Vec<Label>, String> {
    let mut managed = core.to_vec();
    managed.retain(|label| !local.drops.iter().any(|name| same_name(name, &label.name)));

    for change in &local.overrides {
        if !core
            .iter()
            .any(|label| same_name(&label.name, &change.name))
        {
            return Err(format!(
                "label-overrides references unknown core label '{}'",
                change.name
            ));
        }
        let Some(label) = managed
            .iter_mut()
            .find(|label| same_name(&label.name, &change.name))
        else {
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
            return Err(format!(
                "extension '{}' duplicates a core label",
                extension.name
            ));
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
                issues.push(format!(
                    "extension '{}' collides with reserved family '{}'",
                    ext.name,
                    family.trim_end_matches(':')
                ));
            }
        }
    }
    for (i, ext) in local.extensions.iter().enumerate() {
        if local.extensions[..i]
            .iter()
            .any(|other| same_name(&other.name, &ext.name))
        {
            issues.push(format!("duplicate extension '{}'", ext.name));
        }
    }
    for ov in &local.overrides {
        if !core.iter().any(|c| same_name(&c.name, &ov.name)) {
            issues.push(format!(
                "label-override references unknown canonical label '{}'",
                ov.name
            ));
        }
    }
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
