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

