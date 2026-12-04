//! Synchronization of the repository's final `.github/labels.yml` with GitHub.

use std::io::{IsTerminal, Write};
use std::path::Path;

use inquire::Select;

use crate::Error;
use crate::cli::{Standards, SyncRequest};
use crate::standard::labels;

mod confirm;
mod execute;
mod plan;
mod report;
mod target;

use execute::{GhLabelRemote, SyncExecution, execute_remote_sync};
use target::{TargetDecision, TargetRepo, current_target_repo, parse_target_repo, target_decision};

const LABELS_PATH: &str = ".github/labels.yml";

/// Syncs the repository's final `.github/labels.yml` to a GitHub repository.
pub fn run(group: &Standards, request: &SyncRequest, stdout: &mut impl Write) -> Result<(), Error> {
    if group.branch || group.rev.is_some() {
        return Err(Error::Remote(
            "standards sync uses the repository's final .github/labels.yml only; --branch/--rev are not supported"
                .to_string(),
        ));
    }
    let interactive = !request.non_interactive && std::io::stdin().is_terminal();

    let current = current_target_repo();
    let named = request.repo.as_deref().map(parse_target_repo).transpose()?;
    let target = match target_decision(named.clone(), request.target, current.clone(), interactive)?
    {
        TargetDecision::Use(target) => target,
        TargetDecision::Ask => {
            let named = named.expect("an ambiguous target has a named repository");
            let current = current.expect("an ambiguous target has a current repository");
            writeln!(
                stdout,
                "warning: named repository {named} differs from current origin {current}"
            )?;
            let choices = vec![
                format!("current: {current} (load local config)"),
                format!("named: {named} (omit local config)"),
            ];
            let choice = Select::new("Which repository should be synced?", choices)
                .prompt()
                .map_err(|err| Error::Prompt(err.to_string()))?;
            if choice.starts_with("current:") {
                TargetRepo::current(current)
            } else {
                TargetRepo::named(named)
            }
        }
    };

    let manifest = std::fs::read_to_string(Path::new(LABELS_PATH)).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            Error::LabelManifest {
                reason: format!(
                    "{LABELS_PATH} not found; run `standards init` or `standards update` first"
                ),
            }
        } else {
            Error::Io(err)
        }
    })?;
    let labels = labels::parse_manifest(&manifest)?;

    if labels.is_empty() {
        return Err(Error::LabelManifest {
            reason: format!("{LABELS_PATH} contains no labels"),
        });
    }

    let local = labels::LocalConfig::default();
    let managed = labels.clone();
    let selected = plan::select_labels(&labels, request.all);

    if selected.is_empty() {
        return Err(Error::LabelManifest {
            reason: format!(
                "no labels marked with `{}` were found in {LABELS_PATH}",
                labels::AILURA_MARKER
            ),
        });
    }

    writeln!(
        stdout,
        "syncing {} label(s) from {} to {}",
        selected.len(),
        LABELS_PATH,
        target.repo
    )?;

    execute_remote_sync(
        &mut GhLabelRemote,
        SyncExecution {
            repo: &target.repo,
            core: &labels,
            local: &local,
            managed: &managed,
            selected: &selected,
            request,
            interactive,
        },
        stdout,
        &mut confirm::confirm_deletion,
    )
}
