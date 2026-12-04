use std::io::Write;

use crate::Error;
use crate::standard::labels::{self, DeleteReport, Label};

pub(in crate::commands::sync) struct PlanView<'a> {
    pub(in crate::commands::sync) core: &'a [Label],
    pub(in crate::commands::sync) local: &'a labels::LocalConfig,
    pub(in crate::commands::sync) selected: &'a [Label],
    pub(in crate::commands::sync) remote: &'a [String],
    pub(in crate::commands::sync) mismatches: &'a [labels::CaseMismatch],
    pub(in crate::commands::sync) deletions: &'a DeleteReport,
    pub(in crate::commands::sync) show_deletions: bool,
    pub(in crate::commands::sync) dry_run: bool,
}

pub(in crate::commands::sync) fn print_plan(
    stdout: &mut (impl Write + ?Sized),
    plan: PlanView<'_>,
) -> Result<(), Error> {
    let PlanView {
        core,
        local,
        selected,
        remote,
        mismatches,
        deletions,
        show_deletions,
        dry_run,
    } = plan;
    let conditional = if dry_run { "would " } else { "" };
    for label in selected {
        let action = if remote
            .iter()
            .any(|name| labels::same_name(name, &label.name))
        {
            "update"
        } else {
            "create"
        };
        let origin = if local
            .extensions
            .iter()
            .any(|extension| labels::same_name(&extension.name, &label.name))
        {
            "extension"
        } else {
            "core"
        };
        let overrides: Vec<&str> = local
            .overrides
            .iter()
            .filter(|change| labels::same_name(&change.name, &label.name))
            .map(|change| match change.field {
                labels::OverrideField::Color => "color",
                labels::OverrideField::Description => "description",
            })
            .collect();
        let override_detail = if overrides.is_empty() {
            String::new()
        } else {
            format!(", overridden: {}", overrides.join(","))
        };
        writeln!(
            stdout,
            "  {conditional}{action} {} ({}, {origin}{override_detail})",
            label.name, label.color
        )?;
    }
    for dropped in core.iter().filter(|label| {
        local
            .drops
            .iter()
            .any(|name| labels::same_name(name, &label.name))
    }) {
        writeln!(
            stdout,
            "  dropped core {} (excluded from sync and deletion protection)",
            dropped.name
        )?;
    }
    for mismatch in mismatches {
        writeln!(
            stdout,
            "  case mismatch: remote={} canonical={}",
            mismatch.remote, mismatch.canonical
        )?;
    }
    if show_deletions {
        for name in &deletions.protected {
            writeln!(stdout, "  protected {name} (excluded from deletion)")?;
        }
        for name in &deletions.planned {
            writeln!(stdout, "  {conditional}permanently delete {name}")?;
        }
    }
    Ok(())
}

pub(in crate::commands::sync) fn select_labels(labels: &[Label], all: bool) -> Vec<Label> {
    labels
        .iter()
        .filter(|label| all || label.is_ailura())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{PlanView, print_plan, select_labels};
    use crate::standard::labels::{DeleteReport, Label, LocalConfig};

    fn label(name: &str, description: &str) -> Label {
        Label {
            name: name.to_string(),
            color: "0E8A16".to_string(),
            description: description.to_string(),
        }
    }

    #[test]
    fn selects_only_ailura_labels_by_default() {
        let labels = vec![
            label("type:bug", "[Ailura] Bug."),
            label("bug", "Legacy bug"),
            label("ai:trigger", "[Ailura] Trigger."),
        ];

        let selected = select_labels(&labels, false);
        let names: Vec<&str> = selected.iter().map(|label| label.name.as_str()).collect();

        assert_eq!(names, vec!["type:bug", "ai:trigger"]);
    }

    #[test]
    fn selects_all_labels_when_requested() {
        let labels = vec![
            label("type:bug", "[Ailura] Bug."),
            label("bug", "Legacy bug"),
        ];

        let selected = select_labels(&labels, true);

        assert_eq!(selected.len(), 2);
    }

    #[test]
    fn selects_normalized_extensions_by_default() {
        let labels = vec![
            label("type:bug", "[Ailura] Bug."),
            label("legacy-core", "Core label without a marker"),
            label("repo:ready", "[Ailura][*] Repository extension."),
        ];

        let selected = select_labels(&labels, false);
        let names: Vec<&str> = selected.iter().map(|label| label.name.as_str()).collect();

        assert_eq!(names, vec!["type:bug", "repo:ready"]);
    }

    #[test]
    fn plan_wording_distinguishes_dry_runs_from_real_execution() {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let local = LocalConfig::default();
        let deletions = DeleteReport {
            planned: vec!["repository-only".to_string()],
            ..DeleteReport::default()
        };
        let view = |dry_run| PlanView {
            core: &core,
            local: &local,
            selected: &core,
            remote: &[],
            mismatches: &[],
            deletions: &deletions,
            show_deletions: true,
            dry_run,
        };
        let mut dry_run = Vec::new();
        print_plan(&mut dry_run, view(true)).expect("print dry-run plan");
        let mut execution = Vec::new();
        print_plan(&mut execution, view(false)).expect("print execution plan");

        let dry_run = String::from_utf8(dry_run).expect("UTF-8 output");
        let execution = String::from_utf8(execution).expect("UTF-8 output");
        assert!(dry_run.contains("would create type:bug"));
        assert!(dry_run.contains("would permanently delete repository-only"));
        assert!(execution.contains("  create type:bug"));
        assert!(execution.contains("  permanently delete repository-only"));
        assert!(!execution.contains("would create"));
    }
}
