use std::process::Command;

use serde::Deserialize;

use super::Error;

use super::{
    DeleteReport, Label, LabelFailure, SyncAction, SyncReport, SyncedLabel, deletion_plan,
    same_name,
};

const MAX_REMOTE_LABELS: usize = 100_000;

/// Lists every remote label through GitHub's paginated REST API.
///
/// `--slurp` preserves page boundaries as JSON arrays, allowing the complete
/// response to be validated instead of silently accepting a truncated list.
pub fn list_remote_labels(repo: &str) -> Result<Vec<String>, Error> {
    list_remote_labels_with(&ProcessGh, repo)
}

fn list_remote_labels_with(runner: &impl GhRunner, repo: &str) -> Result<Vec<String>, Error> {
    let endpoint = format!("repos/{repo}/labels?per_page=100");
    let result = runner.run(&["api", "--paginate", "--slurp", &endpoint]);
    if result.code != 0 {
        return Err(Error::LabelList {
            repo: repo.to_string(),
            reason: result.output,
        });
    }
    parse_remote_labels(&result.output).map_err(|reason| Error::LabelList {
        repo: repo.to_string(),
        reason,
    })
}

fn parse_remote_labels(output: &str) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct RemoteLabel {
        name: String,
    }

    let pages: Vec<Vec<RemoteLabel>> = serde_json::from_str(output)
        .map_err(|err| format!("invalid paginated `gh api` label response: {err}"))?;
    let count = pages.iter().map(Vec::len).sum();
    if count > MAX_REMOTE_LABELS {
        return Err(format!(
            "remote returned {count} labels, exceeding the defensive limit of {MAX_REMOTE_LABELS}"
        ));
    }

    let mut names = Vec::with_capacity(count);
    for label in pages.into_iter().flatten() {
        if label.name.trim().is_empty() {
            return Err("invalid paginated `gh api` label response: empty label name".to_string());
        }
        names.push(label.name);
    }
    Ok(names)
}

/// Syncs labels to GitHub, continuing after per-label failures.
///
/// GitHub always receives the canonical managed name, including when only the
/// remote capitalization differs. A systemic failure cuts the remaining work.
pub fn sync(repo: &str, labels: &[Label], remote: &[String]) -> SyncReport {
    sync_with(&ProcessGh, repo, labels, remote)
}

fn sync_with(
    runner: &impl GhRunner,
    repo: &str,
    labels: &[Label],
    remote: &[String],
) -> SyncReport {
    let mut report = SyncReport::default();
    for label in labels {
        let exists = remote.iter().any(|name| same_name(name, &label.name));
        match sync_one(runner, repo, label, exists) {
            Ok(action) => report.synced.push(SyncedLabel {
                name: label.name.clone(),
                action,
            }),
            Err(failure) => {
                let systemic = failure.systemic;
                report.failed.push(failure);
                if systemic {
                    break;
                }
            }
        }
    }
    report
}

fn sync_one(
    runner: &impl GhRunner,
    repo: &str,
    label: &Label,
    exists: bool,
) -> Result<SyncAction, LabelFailure> {
    let action = if exists { "edit" } else { "create" };
    let result = label_write(runner, repo, label, action);
    if result.code == 0 {
        return Ok(if exists {
            SyncAction::Updated
        } else {
            SyncAction::Created
        });
    }

    let lower = result.output.to_ascii_lowercase();
    let already_exists = lower.contains("already exists") || lower.contains("already been taken");
    if !exists && already_exists {
        let edit = label_write(runner, repo, label, "edit");
        if edit.code == 0 {
            return Ok(SyncAction::Updated);
        }
        return Err(label_failure(label, edit));
    }

    Err(label_failure(label, result))
}

fn label_write(runner: &impl GhRunner, repo: &str, label: &Label, action: &str) -> GhResult {
    runner.run(&[
        "label",
        action,
        &label.name,
        "--color",
        &label.color,
        "--description",
        &label.description,
        "--repo",
        repo,
    ])
}

fn label_failure(label: &Label, result: GhResult) -> LabelFailure {
    LabelFailure {
        name: label.name.clone(),
        systemic: is_systemic(result.code, &result.output),
        reason: result.output,
    }
}

/// Plans and, unless `dry_run` is set, permanently deletes unmanaged labels.
/// Default and caller-provided protected patterns are always excluded.
pub fn delete_unmanaged_with_keep(
    repo: &str,
    managed: &[Label],
    remote: &[String],
    keep: &[String],
    dry_run: bool,
) -> DeleteReport {
    delete_unmanaged_with(&ProcessGh, repo, managed, remote, keep, dry_run)
}

fn delete_unmanaged_with(
    runner: &impl GhRunner,
    repo: &str,
    managed: &[Label],
    remote: &[String],
    keep: &[String],
    dry_run: bool,
) -> DeleteReport {
    let mut report = deletion_plan(remote, managed, keep);
    if dry_run {
        return report;
    }

    for name in report.planned.clone() {
        let result = runner.run(&["label", "delete", &name, "--repo", repo, "--yes"]);
        if result.code == 0 {
            report.deleted.push(name);
            continue;
        }
        let systemic = is_systemic(result.code, &result.output);
        report.failed.push(LabelFailure {
            name,
            reason: result.output,
            systemic,
        });
        if systemic {
            break;
        }
    }
    report
}

fn is_systemic(code: i32, output: &str) -> bool {
    if code == 127 {
        return true;
    }
    let lower = output.to_ascii_lowercase();
    [
        "authentication",
        "not logged in",
        "gh auth login",
        "bad credentials",
        "unauthorized",
        "forbidden",
        "http 401",
        "http 403",
        "repository not found",
        "could not resolve to a repository",
        "not found",
        "connection refused",
        "connection reset",
        "timed out",
        "timeout",
        "dns",
        "tls",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

#[derive(Debug, PartialEq, Eq)]
struct GhResult {
    code: i32,
    output: String,
}

trait GhRunner {
    fn run(&self, args: &[&str]) -> GhResult;
}

struct ProcessGh;

impl GhRunner for ProcessGh {
    fn run(&self, args: &[&str]) -> GhResult {
        let output = match Command::new("gh").args(args).output() {
            Ok(output) => output,
            Err(err) => {
                return GhResult {
                    code: 127,
                    output: err.to_string(),
                };
            }
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = [stdout.trim(), stderr.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        GhResult {
            code: output.status.code().unwrap_or(1),
            output: message,
        }
    }
}

