use super::composition::same_name;
use super::reconciliation::unmanaged_label_names;
use crate::domain::overrides::Label;

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelChange {
    Create(Label),
    Update(Label),
    Delete(String),
}

pub const DEFAULT_PROTECTED_PATTERNS: &[&str] =
    &["ai", "ai/", "factory/", "release/", "autorelease*"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeletionPlan {
    pub to_delete: Vec<String>,
    pub protected: Vec<String>,
}

pub fn deletion_plan(remote: &[String], managed: &[Label], keep: &[String]) -> DeletionPlan {
    let mut plan = DeletionPlan::default();
    for name in unmanaged_label_names(remote, managed) {
        if is_protected(&name, keep) {
            plan.protected.push(name);
        } else {
            plan.to_delete.push(name);
        }
    }
    plan
}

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

pub const fn deletion_limit(remote_inventory: usize) -> usize {
    let inventory_share = remote_inventory / 5;
    if inventory_share > 10 {
        inventory_share
    } else {
        10
    }
}

pub const fn deletion_threshold_exceeded(planned: usize, remote_inventory: usize) -> bool {
    planned > deletion_limit(remote_inventory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::overrides::Label;

    fn label(name: &str) -> Label {
        Label {
            name: name.into(),
            color: "0E8A16".into(),
            description: "[Ailura] x".into(),
        }
    }

    #[test]
    fn protects_reserved_families_case_insensitively() {
        for name in [
            "ai",
            "AI/run",
            "factory/x",
            "release/v1",
            "autorelease: tagged",
        ] {
            assert!(is_protected(name, &[]), "{name}");
        }
        assert!(!is_protected("type:bug", &[]));
    }

    #[test]
    fn deletion_threshold_matches_contract() {
        assert_eq!(deletion_limit(0), 10);
        assert!(!deletion_threshold_exceeded(10, 0));
        assert!(deletion_threshold_exceeded(11, 0));
    }

    #[test]
    fn deletion_plan_separates_protected_and_deletable() {
        let remote = vec!["type:bug".into(), "ai".into(), "custom".into()];
        let managed = vec![label("type:bug")];
        let plan = deletion_plan(&remote, &managed, &[]);
        assert_eq!(plan.protected, vec!["ai"]);
        assert_eq!(plan.to_delete, vec!["custom"]);
    }
}
