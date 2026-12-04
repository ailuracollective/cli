use super::{DeleteReport, Label, same_name, unmanaged_label_names};

/// Labels that are never considered unmanaged deletion candidates by default.
///
/// `autorelease*` is a prefix glob on purpose: release automation uses both the
/// `autorelease/` family and release-please's `autorelease: tagged` form.
pub const DEFAULT_PROTECTED_PATTERNS: &[&str] =
    &["ai", "ai/", "factory/", "release/", "autorelease*"];

/// Partitions unmanaged remote labels into deletion candidates and protected names.
pub fn deletion_plan(remote: &[String], managed: &[Label], keep: &[String]) -> DeleteReport {
    let mut report = DeleteReport::default();
    for name in unmanaged_label_names(remote, managed) {
        if is_protected(&name, keep) {
            report.protected.push(name);
        } else {
            report.planned.push(name);
        }
    }
    report
}

/// Whether a remote label matches a default or additional protected pattern.
pub fn is_protected(name: &str, keep: &[String]) -> bool {
    DEFAULT_PROTECTED_PATTERNS
        .iter()
        .any(|pattern| matches_pattern(name, pattern))
        || keep.iter().any(|pattern| matches_pattern(name, pattern))
}

fn matches_pattern(name: &str, pattern: &str) -> bool {
    if pattern.ends_with('/') {
        starts_with_ignore_ascii_case(name, pattern)
    } else if let Some(prefix) = pattern.strip_suffix('*') {
        starts_with_ignore_ascii_case(name, prefix)
    } else {
        same_name(name, pattern)
    }
}

fn starts_with_ignore_ascii_case(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Maximum number of deletions allowed without `--force` for an inventory.
pub const fn deletion_limit(remote_inventory: usize) -> usize {
    let inventory_share = remote_inventory / 5;
    if inventory_share > 10 {
        inventory_share
    } else {
        10
    }
}

/// Whether a planned deletion count exceeds the non-forced safety limit.
pub const fn deletion_threshold_exceeded(planned: usize, remote_inventory: usize) -> bool {
    planned > deletion_limit(remote_inventory)
}

#[cfg(test)]
mod tests {
    use super::{deletion_limit, deletion_plan, deletion_threshold_exceeded, is_protected};
    use crate::standard::labels::Label;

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
