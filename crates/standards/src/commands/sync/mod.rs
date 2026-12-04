//! Synchronization of the repository's final `.github/labels.yml` with GitHub.

use std::io::IsTerminal;
use std::path::Path;

use ailura_core::{InquirePrompter, Prompter};

use crate::Error;
use crate::RunContext;
use crate::cli::{Standards, SyncRequest};
use crate::standard::labels;

mod action;
pub(crate) mod ext;
pub(crate) mod input;
mod report;

use action::execute::{GhLabelRemote, SyncExecution, execute_remote_sync};
use ext::target::{
    TargetDecision, TargetRepo, current_target_repo, parse_target_repo, target_decision,
};

const LABELS_PATH: &str = ".github/labels.yml";

/// Syncs the repository's final `.github/labels.yml` to a GitHub repository.
pub fn run(
    group: &Standards,
    request: &SyncRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    if group.scope.branch || group.scope.rev.is_some() {
        return Err(Error::Remote(
            "standards sync uses the repository's final .github/labels.yml only; --branch/--rev are not supported"
                .to_string(),
        ));
    }
    let mode = ailura_core::resolve_mode(
        request.interactive,
        request.non_interactive,
        std::io::stdin().is_terminal(),
    )
    .map_err(|e| Error::Prompt(e.to_string()))?;
    let interactive = matches!(mode, ailura_core::InteractionMode::Interactive);

    let current = current_target_repo();
    let named = request.repo.as_deref().map(parse_target_repo).transpose()?;
    let target = match target_decision(named.clone(), request.target, current.clone(), interactive)?
    {
        TargetDecision::Use(target) => target,
        TargetDecision::Ask => {
            let named = named.expect("an ambiguous target has a named repository");
            let current = current.expect("an ambiguous target has a current repository");
            writeln!(
                ctx.stderr,
                "warning: named repository {named} differs from current origin {current}"
            )?;
            let choices = [
                format!("current: {current} (load local config)"),
                format!("named: {named} (omit local config)"),
            ];
            let choice_refs: Vec<&str> = choices.iter().map(|s| s.as_str()).collect();
            let p = InquirePrompter;
            let idx = p
                .select("Which repository should be synced?", &choice_refs, 0)
                .map_err(|err| match err {
                    ailura_core::PromptError::Cancelled => Error::Prompt("cancelled".to_string()),
                    ailura_core::PromptError::NoTerminal => Error::NoTerminal,
                    ailura_core::PromptError::Other(s) => Error::Prompt(s),
                })?;
            if idx == 0 {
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
    let selected = action::plan::select_labels(&labels, request.all);

    if selected.is_empty() {
        return Err(Error::LabelManifest {
            reason: format!(
                "no labels marked with `{}` were found in {LABELS_PATH}",
                labels::AILURA_MARKER
            ),
        });
    }

    if ctx.format != ailura_core::OutputFormat::Json {
        writeln!(
            ctx.stderr,
            "syncing {} label(s) from {} to {}",
            selected.len(),
            LABELS_PATH,
            target.repo
        )?;
    }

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
            format: ctx.format,
        },
        ctx,
        &mut ext::confirm::confirm_deletion,
    )
}
