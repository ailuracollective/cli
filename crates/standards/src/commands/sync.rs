//! Synchronization of the standard's labels with a GitHub repository.

use std::io::{IsTerminal, Write};

use inquire::Select;

use crate::Error;
use crate::cli::{Standards, SyncRequest};
use crate::standard::labels;
use crate::version::resolve;

mod confirm;
mod execute;
mod plan;
mod report;
mod target;

use execute::{GhLabelRemote, SyncExecution, execute_remote_sync};
use plan::select_labels;
use target::{TargetDecision, TargetRepo, current_target_repo, parse_target_repo, target_decision};

/// The labels manifest inside the standard snapshot.
const LABELS_PATH: &str = ".github/labels.yml";

/// Syncs the standard's Ailura labels to a GitHub repository.
pub fn run(group: &Standards, request: &SyncRequest, stdout: &mut impl Write) -> Result<(), Error> {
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

    let (transport, store) = super::compose(group.repo())?;
    let (snapshot, reference) =
        resolve::snapshot(group.repo(), &group.source(), &transport, &store)?;

    let manifest = snapshot.read(LABELS_PATH)?;
    let core = labels::parse_manifest(&manifest)?;
    let local = if target.load_local {
        labels::load_local_config(std::path::Path::new("."))?
    } else {
        writeln!(
            stdout,
            "local config omitted for explicitly named remote repository"
        )?;
        labels::LocalConfig::default()
    };
    let managed = labels::effective_labels(&core, &local)?;
    let selected = select_labels(&managed, request.all);

    if selected.is_empty() {
        return Err(Error::LabelManifest {
            reason: if request.all {
                "the manifest contains no labels".to_string()
            } else {
                format!(
                    "no labels marked with `{}` were found in {LABELS_PATH}",
                    labels::AILURA_MARKER
                )
            },
        });
    }

    let core_count = managed.len().saturating_sub(local.extensions.len());
    writeln!(
        stdout,
        "managed: {core_count} core, {} dropped, {} override(s), {} extension(s)",
        local.drops.len(),
        local.overrides.len(),
        local.extensions.len()
    )?;
    writeln!(
        stdout,
        "syncing {} label(s) from {}@{} to {}",
        selected.len(),
        group.repo(),
        reference,
        target.repo
    )?;

    execute_remote_sync(
        &mut GhLabelRemote,
        SyncExecution {
            repo: &target.repo,
            core: &core,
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
