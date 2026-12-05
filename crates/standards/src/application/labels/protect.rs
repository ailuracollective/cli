#[cfg_attr(not(test), allow(unused_imports))]
pub use crate::domain::labels::protection::{
    deletion_limit, deletion_threshold_exceeded, is_protected,
};

use super::{DeleteReport, Label};

/// Partitions unmanaged remote labels into deletion candidates and protected names.
pub fn deletion_plan(remote: &[String], managed: &[Label], keep: &[String]) -> DeleteReport {
    let plan = crate::domain::labels::protection::deletion_plan(remote, managed, keep);
    DeleteReport {
        planned: plan.to_delete,
        protected: plan.protected,
        deleted: Vec::new(),
        failed: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{deletion_limit, deletion_plan, deletion_threshold_exceeded, is_protected};
    use crate::application::labels::Label;

    fn label(name: &str) -> Label {
        Label {
            name: name.to_string(),
            color: "0E8A16".to_string(),
            description: "[Ailura] Test label.".to_string(),
        }
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn default_patterns_protect_factory_and_release_labels_case_insensitively() {
        for name in [
            "ai",
            "AI",
            "ai/run",
            "AI/review",
            "factory/run",
            "Factory/Done",
            "release/v1",
            "RELEASE/created",
            "autorelease/published",
            "AutoRelease/Tagged",
            "autorelease: pending",
            "autorelease: tagged",
        ] {
            assert!(is_protected(name, &[]), "{name} must be protected");
        }
        assert!(!is_protected("ai:trigger", &[]));
        assert!(!is_protected("airstrip", &[]));
        assert!(!is_protected("type:bug", &[]));
    }

    #[test]
    fn custom_patterns_support_exact_family_and_trailing_glob_matching() {
        let keep = strings(&["My-Label", "Meta/", "Old-*"]);
        assert!(is_protected("my-label", &keep));
        assert!(is_protected("META/ready", &keep));
        assert!(is_protected("old-type", &keep));
        assert!(!is_protected("prefix-my-label", &keep));
        assert!(!is_protected("meta", &keep));
        assert!(!is_protected("new-type", &keep));
    }

    #[test]
    fn deletion_plan_partitions_protected_labels_without_losing_remote_order() {
        let managed = vec![label("Type:Bug")];
        let remote = strings(&[
            "type:bug",
            "AI",
            "repository-only",
            "factory/run",
            "old-one",
            "release/v1",
            "other",
        ]);
        let keep = strings(&["old-*"]);
        let plan = deletion_plan(&remote, &managed, &keep);
        assert_eq!(plan.planned, strings(&["repository-only", "other"]));
        assert_eq!(
            plan.protected,
            strings(&["AI", "factory/run", "old-one", "release/v1"])
        );
    }

    #[test]
    fn deletion_threshold_uses_the_ten_label_floor_and_integer_inventory_share() {
        assert_eq!(deletion_limit(0), 10);
        assert_eq!(deletion_limit(54), 10);
        assert_eq!(deletion_limit(55), 11);
        assert_eq!(deletion_limit(86), 17);
        assert!(!deletion_threshold_exceeded(10, 0));
        assert!(deletion_threshold_exceeded(11, 0));
        assert!(!deletion_threshold_exceeded(11, 55));
        assert!(deletion_threshold_exceeded(12, 55));
        assert!(!deletion_threshold_exceeded(17, 86));
        assert!(deletion_threshold_exceeded(18, 86));
    }
}
