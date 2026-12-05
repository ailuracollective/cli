use crate::Error;
use crate::RunContext;
use crate::cli::SyncRequest;
use crate::infrastructure::github::labels as gh_labels;
use crate::standard::labels::{self, DeleteReport, Label, SyncReport};

use super::super::ext::confirm::confirmation_policy;
use super::super::report::{count_actions, print_delete_details, print_sync_details};
use super::plan::{PlanView, print_plan};

pub(in crate::commands::sync) trait LabelRemote {
    fn list(&mut self, repo: &str) -> Result<Vec<String>, Error>;
    fn sync(&mut self, repo: &str, labels: &[Label], remote: &[String]) -> SyncReport;
    fn delete_unmanaged(
        &mut self,
        repo: &str,
        managed: &[Label],
        remote: &[String],
        keep: &[String],
        dry_run: bool,
    ) -> DeleteReport;
}

pub(in crate::commands::sync) struct GhLabelRemote;

impl LabelRemote for GhLabelRemote {
    fn list(&mut self, repo: &str) -> Result<Vec<String>, Error> {
        gh_labels::list_remote_labels(repo).map_err(Into::into)
    }

    fn sync(&mut self, repo: &str, labels: &[Label], remote: &[String]) -> SyncReport {
        gh_labels::sync(repo, labels, remote)
    }

    fn delete_unmanaged(
        &mut self,
        repo: &str,
        managed: &[Label],
        remote: &[String],
        keep: &[String],
        dry_run: bool,
    ) -> DeleteReport {
        gh_labels::delete_unmanaged_with_keep(repo, managed, remote, keep, dry_run)
    }
}

pub(in crate::commands::sync) struct SyncExecution<'a> {
    pub(in crate::commands::sync) repo: &'a str,
    pub(in crate::commands::sync) core: &'a [Label],
    pub(in crate::commands::sync) local: &'a labels::LocalConfig,
    pub(in crate::commands::sync) managed: &'a [Label],
    pub(in crate::commands::sync) selected: &'a [Label],
    pub(in crate::commands::sync) request: &'a SyncRequest,
    pub(in crate::commands::sync) interactive: bool,
    pub(in crate::commands::sync) format: cli_core::OutputFormat,
}

pub(in crate::commands::sync) fn execute_remote_sync(
    remote_operations: &mut impl LabelRemote,
    execution: SyncExecution<'_>,
    ctx: &mut RunContext<'_>,
    confirm: &mut impl FnMut(usize, &str) -> Result<bool, Error>,
) -> Result<(), Error> {
    let SyncExecution {
        repo,
        core,
        local,
        managed,
        selected,
        request,
        interactive,
        format,
    } = execution;

    // All executions read the remote once. Besides enabling case-safe updates,
    // this makes deletion a single plan based on one consistent managed set.
    let remote = match remote_operations.list(repo) {
        Ok(remote) => remote,
        Err(err) => {
            if format == cli_core::OutputFormat::Json {
                // error will be rendered by runtime
            } else {
                writeln!(ctx.stderr, "summary: 0 synced, 0 deleted, 1 failed")?;
            }
            return Err(err);
        }
    };
    let mismatches = labels::case_mismatches(&remote, managed);
    let deletions = remote_operations.delete_unmanaged(repo, managed, &remote, &request.keep, true);
    let threshold_exceeded = request.delete_unmanaged
        && labels::deletion_threshold_exceeded(deletions.planned.len(), remote.len());

    if request.dry_run {
        print_plan(
            ctx.stderr,
            PlanView {
                core,
                local,
                selected,
                remote: &remote,
                mismatches: &mismatches,
                deletions: &deletions,
                show_deletions: request.delete_unmanaged,
                dry_run: true,
            },
        )?;
        if threshold_exceeded {
            writeln!(
                ctx.stderr,
                "warning: deletion threshold would block real deletion without --force: {} planned deletion(s) exceed the limit of {} for {} remote label(s)",
                deletions.planned.len(),
                labels::deletion_limit(remote.len()),
                remote.len()
            )?;
        }
        let creates = selected
            .iter()
            .filter(|label| {
                !remote
                    .iter()
                    .any(|name| labels::same_name(name, &label.name))
            })
            .count();
        let updates = selected.len() - creates;
        let delete_count = if request.delete_unmanaged {
            deletions.planned.len()
        } else {
            0
        };
        if format == cli_core::OutputFormat::Json {
            let out = serde_json::json!({
                "command": "sync",
                "repository": repo,
                "dry_run": true,
                "selected": selected.len(),
                "create": creates,
                "update": updates,
                "delete": delete_count,
                "failed": 0,
            });
            cli_core::output::write_json_line(ctx.stdout, &out)
                .map_err(|e| Error::Remote(e.to_string()))?;
        } else {
            writeln!(
                ctx.stdout,
                "dry-run summary: {} to sync ({creates} create, {updates} update), {delete_count} to delete, 0 failed",
                selected.len()
            )?;
            writeln!(ctx.stdout, "dry run: no remote labels changed")?;
        }
        return Ok(());
    }

    if threshold_exceeded && !request.force {
        return Err(Error::DeletionThresholdExceeded {
            planned: deletions.planned.len(),
            limit: labels::deletion_limit(remote.len()),
            remote: remote.len(),
        });
    }

    if confirmation_policy(request, interactive, deletions.planned.len())?
        && !confirm(deletions.planned.len(), repo)?
    {
        if format == cli_core::OutputFormat::Json {
            let out = serde_json::json!({"command":"sync","repository":repo,"cancelled":true,"synced":0,"deleted":0,"failed":0});
            cli_core::output::write_json_line(ctx.stdout, &out)
                .map_err(|e| Error::Remote(e.to_string()))?;
        } else {
            writeln!(
                ctx.stdout,
                "deletion cancelled; no remote labels were changed"
            )?;
            writeln!(ctx.stdout, "summary: 0 synced, 0 deleted, 0 failed")?;
        }
        return Ok(());
    }

    if request.verbose {
        print_plan(
            ctx.stderr,
            PlanView {
                core,
                local,
                selected,
                remote: &remote,
                mismatches: &mismatches,
                deletions: &deletions,
                show_deletions: request.delete_unmanaged,
                dry_run: false,
            },
        )?;
    }

    let synced = remote_operations.sync(repo, selected, &remote);
    print_sync_details(ctx.stderr, &synced, request.verbose)?;

    let deleted = if request.delete_unmanaged
        && !deletions.planned.is_empty()
        && !synced.systemic_failure()
    {
        // The plan contains only labels that were unmanaged before syncing. Sync
        // creates or updates managed names only, so it cannot make a planned name
        // managed or add a name to this fixed plan. Every planned name therefore
        // remains outside the managed set at this execution boundary; concurrent
        // external changes are outside this snapshot's consistency guarantee.
        let report =
            remote_operations.delete_unmanaged(repo, managed, &remote, &request.keep, false);
        print_delete_details(ctx.stderr, &report, request.verbose)?;
        report
    } else {
        if request.delete_unmanaged && synced.systemic_failure() {
            writeln!(ctx.stdout, "deletion skipped after systemic sync failure")?;
        }
        DeleteReport::default()
    };

    let created = count_actions(&synced, labels::SyncAction::Created);
    let updated = count_actions(&synced, labels::SyncAction::Updated);
    let failed = synced.failed.len() + deleted.failed.len();
    if format == cli_core::OutputFormat::Json {
        let out = serde_json::json!({
            "command":"sync",
            "repository":repo,
            "dry_run":false,
            "synced": synced.synced.len(),
            "created": created,
            "updated": updated,
            "deleted": deleted.deleted.len(),
            "failed": failed,
        });
        cli_core::output::write_json_line(ctx.stdout, &out)
            .map_err(|e| Error::Remote(e.to_string()))?;
    } else {
        writeln!(
            ctx.stdout,
            "summary: {} synced ({created} created, {updated} updated), {} deleted, {failed} failed",
            synced.synced.len(),
            deleted.deleted.len()
        )?;
    }

    if failed > 0 {
        return Err(Error::LabelOperationsFailed { count: failed });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{LabelRemote, SyncExecution, execute_remote_sync};
    use crate::Error;
    use crate::cli::SyncRequest;
    use crate::standard::labels::{
        DeleteReport, Label, LabelFailure, LocalConfig, SyncReport, deletion_plan,
    };

    fn label(name: &str, description: &str) -> Label {
        Label {
            name: name.to_string(),
            color: "0E8A16".to_string(),
            description: description.to_string(),
        }
    }

    fn request() -> SyncRequest {
        SyncRequest {
            repo: None,
            dry_run: false,
            all: false,
            delete_unmanaged: false,
            yes: false,
            force: false,
            keep: Vec::new(),
            non_interactive: false,
            interactive: false,
            target: None,
            verbose: false,
        }
    }

    #[derive(Default)]
    struct FakeRemote {
        remote: Vec<String>,
        sync_report: SyncReport,
        delete_report: DeleteReport,
        sync_calls: usize,
        delete_calls: usize,
        attempted_deletions: Vec<String>,
    }

    impl LabelRemote for FakeRemote {
        fn list(&mut self, _repo: &str) -> Result<Vec<String>, Error> {
            Ok(self.remote.clone())
        }

        fn sync(&mut self, _repo: &str, _labels: &[Label], _remote: &[String]) -> SyncReport {
            self.sync_calls += 1;
            self.sync_report.clone()
        }

        fn delete_unmanaged(
            &mut self,
            _repo: &str,
            managed: &[Label],
            remote: &[String],
            keep: &[String],
            dry_run: bool,
        ) -> DeleteReport {
            let plan = deletion_plan(remote, managed, keep);
            if dry_run {
                plan
            } else {
                self.delete_calls += 1;
                self.attempted_deletions = plan.planned.clone();
                DeleteReport {
                    planned: plan.planned,
                    protected: plan.protected,
                    deleted: self.delete_report.deleted.clone(),
                    failed: self.delete_report.failed.clone(),
                }
            }
        }
    }

    fn execute(
        remote: &mut FakeRemote,
        request: &SyncRequest,
        interactive: bool,
        confirmed: bool,
    ) -> (Result<(), Error>, String, usize) {
        let core = vec![label("type:bug", "[Ailura] Bug.")];
        let local = LocalConfig::default();
        let managed = core.clone();
        let selected = core.clone();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut ctx = crate::RunContext {
            stdout: &mut stdout,
            stderr: &mut stderr,
            format: cli_core::OutputFormat::Human,
            verbose: false,
        };
        let mut confirmations = 0;
        let result = execute_remote_sync(
            remote,
            SyncExecution {
                repo: "acme/repo",
                core: &core,
                local: &local,
                managed: &managed,
                selected: &selected,
                request,
                interactive,
                format: cli_core::OutputFormat::Human,
            },
            &mut ctx,
            &mut |_, _| {
                confirmations += 1;
                Ok(confirmed)
            },
        );
        let stdout = String::from_utf8(stdout).expect("UTF-8 output");
        let stderr = String::from_utf8(stderr).expect("UTF-8 output");
        // Return combined output for test convenience (tests check text presence).
        (result, format!("{stderr}{stdout}"), confirmations)
    }

    #[test]
    fn non_interactive_deletion_without_yes_fails_before_any_mutation() {
        let mut remote = FakeRemote {
            remote: vec!["type:bug".to_string(), "repository-only".to_string()],
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.non_interactive = true;

        let (result, _, confirmations) = execute(&mut remote, &request, false, true);

        assert!(matches!(result, Err(Error::DeleteConfirmationRequired)));
        assert_eq!(remote.sync_calls, 0);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 0);
    }

    #[test]
    fn empty_non_interactive_deletion_plan_does_not_require_yes() {
        let mut remote = FakeRemote {
            remote: vec!["type:bug".to_string()],
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.non_interactive = true;

        let (result, _, confirmations) = execute(&mut remote, &request, false, false);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(remote.sync_calls, 1);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 0);
    }

    #[test]
    fn dry_run_with_deletion_needs_no_confirmation_and_mutates_nothing() {
        let mut remote = FakeRemote {
            remote: vec!["type:bug".to_string(), "repository-only".to_string()],
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.non_interactive = true;
        request.dry_run = true;

        let (result, output, confirmations) = execute(&mut remote, &request, false, false);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(remote.sync_calls, 0);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 0);
        assert!(output.contains("dry run: no remote labels changed"));
    }

    #[test]
    fn systemic_sync_failure_skips_deletion() {
        let mut remote = FakeRemote {
            remote: vec!["type:bug".to_string(), "repository-only".to_string()],
            sync_report: SyncReport {
                synced: Vec::new(),
                failed: vec![LabelFailure {
                    name: "type:bug".to_string(),
                    reason: "bad credentials".to_string(),
                    systemic: true,
                }],
            },
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.yes = true;

        let (result, output, _) = execute(&mut remote, &request, false, true);

        assert!(matches!(
            result,
            Err(Error::LabelOperationsFailed { count: 1 })
        ));
        assert_eq!(remote.delete_calls, 0);
        assert!(output.contains("deletion skipped after systemic sync failure"));
    }

    #[test]
    fn operation_failures_return_an_aggregate_error() {
        let mut remote = FakeRemote {
            sync_report: SyncReport {
                synced: Vec::new(),
                failed: vec![LabelFailure {
                    name: "type:bug".to_string(),
                    reason: "invalid label".to_string(),
                    systemic: false,
                }],
            },
            ..FakeRemote::default()
        };

        let (result, _, _) = execute(&mut remote, &request(), false, true);

        assert!(matches!(
            result,
            Err(Error::LabelOperationsFailed { count: 1 })
        ));
    }

    #[test]
    fn declined_deletion_is_a_successful_cancellation_without_mutations() {
        let mut remote = FakeRemote {
            remote: vec!["type:bug".to_string(), "repository-only".to_string()],
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;

        let (result, output, confirmations) = execute(&mut remote, &request, true, false);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(remote.sync_calls, 0);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 1);
        assert!(output.contains("deletion cancelled; no remote labels were changed"));
    }

    fn threshold_remote() -> Vec<String> {
        std::iter::once("type:bug".to_string())
            .chain((1..=11).map(|index| format!("repository-only-{index}")))
            .collect()
    }

    #[test]
    fn protected_labels_are_reported_and_never_deleted_even_with_force() {
        let mut remote = FakeRemote {
            remote: [
                "type:bug",
                "AI",
                "ai/run",
                "Factory/Review",
                "release/v1",
                "AUTORELEASE/published",
                "old-one",
                "repository-only",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.yes = true;
        request.force = true;
        request.keep = vec!["old-*".to_string()];
        request.verbose = true;

        let (result, output, _) = execute(&mut remote, &request, false, true);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(remote.delete_calls, 1);
        assert_eq!(remote.attempted_deletions, vec!["repository-only"]);
        for name in [
            "AI",
            "ai/run",
            "Factory/Review",
            "release/v1",
            "AUTORELEASE/published",
            "old-one",
        ] {
            assert!(
                output.contains(&format!("protected {name} (excluded from deletion)")),
                "missing protected report for {name}:\n{output}"
            );
        }
    }

    #[test]
    fn deletion_threshold_blocks_before_confirmation_or_mutation_without_force() {
        let mut remote = FakeRemote {
            remote: threshold_remote(),
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.yes = true;

        let (result, _, confirmations) = execute(&mut remote, &request, false, true);

        let err = result.expect_err("threshold must block deletion");
        assert_eq!(
            err.to_string(),
            "deletion safeguard: 11 planned deletion(s) exceed the limit of 10 for 12 remote label(s); use --force to bypass the deletion threshold (protected labels are never deleted)"
        );
        assert_eq!(remote.sync_calls, 0);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 0);
    }

    #[test]
    fn deletion_threshold_allows_deletion_with_force() {
        let mut remote = FakeRemote {
            remote: threshold_remote(),
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.yes = true;
        request.force = true;

        let (result, _, _) = execute(&mut remote, &request, false, true);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(remote.sync_calls, 1);
        assert_eq!(remote.delete_calls, 1);
        assert_eq!(remote.attempted_deletions.len(), 11);
    }

    #[test]
    fn force_does_not_bypass_non_interactive_confirmation() {
        let mut remote = FakeRemote {
            remote: threshold_remote(),
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.force = true;
        request.non_interactive = true;

        let (result, _, confirmations) = execute(&mut remote, &request, false, false);

        assert!(matches!(result, Err(Error::DeleteConfirmationRequired)));
        assert_eq!(remote.sync_calls, 0);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 0);
    }

    #[test]
    fn dry_run_reports_protection_and_warns_instead_of_blocking_threshold() {
        let mut remote_names = threshold_remote();
        remote_names.push("AI".to_string());
        let mut remote = FakeRemote {
            remote: remote_names,
            ..FakeRemote::default()
        };
        let mut request = request();
        request.delete_unmanaged = true;
        request.non_interactive = true;
        request.dry_run = true;

        let (result, output, confirmations) = execute(&mut remote, &request, false, false);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(remote.sync_calls, 0);
        assert_eq!(remote.delete_calls, 0);
        assert_eq!(confirmations, 0);
        assert!(
            output.contains("protected AI (excluded from deletion)"),
            "{output}"
        );
        assert!(
            output.contains(
                "warning: deletion threshold would block real deletion without --force: 11 planned deletion(s) exceed the limit of 10 for 13 remote label(s)"
            ),
            "{output}"
        );
    }
}
