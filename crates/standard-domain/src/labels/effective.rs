use super::{CaseMismatch, Label, LocalConfig};
use crate::Error;
pub use crate::domain::labels::composition::RESERVED_FAMILIES;

pub fn effective_labels(core: &[Label], local: &LocalConfig) -> Result<Vec<Label>, Error> {
    crate::domain::labels::composition::effective_labels(core, local)
        .map_err(|reason| Error::LabelLocal { reason })
}

pub fn detect_collisions(core: &[Label], local: &LocalConfig) -> Vec<String> {
    crate::domain::labels::composition::detect_collisions(core, local)
}

pub fn unmanaged_label_names(remote: &[String], managed: &[Label]) -> Vec<String> {
    crate::domain::labels::reconciliation::unmanaged_label_names(remote, managed)
}

pub fn case_mismatches(remote: &[String], managed: &[Label]) -> Vec<CaseMismatch> {
    crate::domain::labels::reconciliation::case_mismatches(remote, managed)
        .into_iter()
        .map(|m| CaseMismatch {
            remote: m.remote,
            canonical: m.canonical,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{effective_labels, unmanaged_label_names};
    use crate::labels::Label;
    use crate::labels::local::parse_local_config;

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
            "label-overrides:\n  - name: type:bug\n    field: color\n    value: ABCDEF\n  - name: type:bug\n    field: description\n    value: Custom bug description\ndrops:\n  - name: type:legacy\n    reason: unused\n",
        ).expect("parse local config");
        let managed = effective_labels(&core, &config).expect("effective labels");
        assert_eq!(managed.len(), 1);
        assert_eq!(managed[0].name, "type:bug");
        assert_eq!(managed[0].color, "ABCDEF");
        assert_eq!(managed[0].description, "[Ailura] Custom bug description");
    }

    #[test]
    fn preserves_an_override_description_that_already_has_the_marker() {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let config = parse_local_config("label-overrides:\n  - name: type:bug\n    field: description\n    value: '[Ailura] Custom bug.'\n").expect("parse local config");
        let managed = effective_labels(&core, &config).expect("effective labels");
        assert_eq!(managed[0].description, "[Ailura] Custom bug.");
    }

    #[test]
    fn preserves_the_custom_marker_on_core_description_overrides() {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let config = parse_local_config("label-overrides:\n  - name: type:bug\n    field: description\n    value: '[Ailura][*] Custom bug.'\n").expect("parse local config");
        let managed = effective_labels(&core, &config).expect("effective labels");
        assert_eq!(managed[0].description, "[Ailura][*] Custom bug.");
    }

    #[test]
    fn reports_unmanaged_labels_not_in_effective_set() {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let local = crate::labels::LocalConfig::default();
        let managed = effective_labels(&core, &local).expect("effective");
        let remote = vec!["type:bug".to_string(), "custom".to_string()];
        assert_eq!(unmanaged_label_names(&remote, &managed), vec!["custom"]);
    }
}
