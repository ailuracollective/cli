use crate::application::labels::{self, Label, LocalConfig};

use crate::Error;

pub trait LabelCodec {
    fn parse(&self, text: &str) -> Result<Vec<Label>, Error>;
    fn render(&self, labels: &[Label]) -> String;
}

/// Result of composing canonical labels with local overrides and existing labels.
#[derive(Debug, Clone)]
pub struct ComposedLabels {
    /// Local config after absorbing unknown existing labels as extensions.
    pub local: LocalConfig,
    /// Effective managed labels (core + overrides + extensions, minus drops).
    pub managed: Vec<Label>,
    /// Collision messages (extension overriding a core label).
    pub collisions: Vec<String>,
    /// Rendered YAML for the managed set.
    pub yaml: String,
}

/// Compose labels using the canonical core, local config, and optional existing
/// `.github/labels.yml` content.
///
/// Unknown labels present in `existing_labels_yaml` are absorbed as extensions
/// when they are not core, not already an extension, and not dropped. This
/// preserves the behavior previously duplicated in lock and adoption.
pub fn compose(
    codec: &dyn LabelCodec,
    core: &[Label],
    mut local: LocalConfig,
    existing_labels_yaml: Option<&str>,
) -> Result<ComposedLabels, Error> {
    if let Some(text) = existing_labels_yaml {
        if let Ok(existing) = codec.parse(text) {
            for label in existing {
                let in_core = core
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(&label.name));
                let in_extensions = local
                    .extensions
                    .iter()
                    .any(|e| e.name.eq_ignore_ascii_case(&label.name));
                let dropped = local
                    .drops
                    .iter()
                    .any(|d| d.eq_ignore_ascii_case(&label.name));
                if !in_core && !in_extensions && !dropped {
                    local.extensions.push(label);
                }
            }
        }
    }

    let collisions = labels::detect_collisions(core, &local);
    let managed = labels::effective_labels(core, &local)?;
    let yaml = codec.render(&managed);

    Ok(ComposedLabels {
        local,
        managed,
        collisions,
        yaml,
    })
}
