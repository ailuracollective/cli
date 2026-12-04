use std::io::{IsTerminal, Write};

use ailura_core::{InquirePrompter, Prompter};

use crate::Error;
use crate::commands::init::input::owners;
use crate::standard::adoption::{Adoption, CodeownersMode};
use crate::standard::materialize::Plan;

/// Asks every answer a flag did not already provide.
///
/// The only module that knows a prompt exists; [`crate::commands::init`] decides
/// what to do with the answers.
pub(crate) fn ask_common(
    adoption: &mut Adoption,
    request: &crate::standard::engine::CommonRequest,
    ask_version: bool,
) -> Result<(), Error> {
    // interactive mode already resolved by caller; this function is only called in interactive mode.
    if !std::io::stdin().is_terminal() {
        return Err(Error::NoTerminal);
    }

    let p = InquirePrompter;

    if ask_version {
        adoption.version = p
            .text("Version of the standard to adopt:", Some(&adoption.version))
            .map_err(map_prompt)?;
    }

    if !request.no_codeowners && request.codeowners.is_empty() {
        let (cursor, existing) = match &adoption.codeowners {
            CodeownersMode::Owners(owners) => (1, owners.join(", ")),
            CodeownersMode::Skip => (2, String::new()),
            CodeownersMode::Keep => (0, String::new()),
        };

        let choice = p
            .select(
                "CODEOWNERS:",
                &[
                    "keep the existing file",
                    "generate it for the adopted artifacts",
                    "do not write it",
                ],
                cursor,
            )
            .map_err(map_prompt)?;

        adoption.codeowners = match choice {
            1 => {
                let raw = p
                    .text(
                        "Owners (comma separated):",
                        if existing.is_empty() {
                            None
                        } else {
                            Some(&existing)
                        },
                    )
                    .map_err(map_prompt)?;
                let parsed = owners::split(&raw);
                owners::validate(&parsed)?;
                CodeownersMode::Owners(parsed)
            }
            2 => CodeownersMode::Skip,
            _ => CodeownersMode::Keep,
        };
    }

    if !request.policy && !request.no_policy {
        adoption.policy = p
            .confirm(
                "Install the policy gate (.github/workflows/policy.yml)?",
                adoption.policy,
            )
            .map_err(map_prompt)?;
    }

    if !request.status_comment && !request.no_status_comment {
        adoption.status_comment = p
            .confirm(
                "Enable the pull-request status comment? It needs a token secret.",
                adoption.status_comment,
            )
            .map_err(map_prompt)?;
    }

    if !request.release && !request.no_release {
        adoption.release = if p
            .confirm(
                "Use Release Please for versioning and changelogs?",
                adoption.uses_release_please(),
            )
            .map_err(map_prompt)?
        {
            "release-please".to_string()
        } else {
            "none".to_string()
        };
    }

    if !request.deploy && !request.no_deploy {
        adoption.deploy = p
            .confirm("Record that this repository deploys?", adoption.deploy)
            .map_err(map_prompt)?;
    }

    if !request.conventions && !request.no_conventions {
        adoption.conventions = p
            .confirm(
                "Copy the organization conventions when missing?",
                adoption.conventions,
            )
            .map_err(map_prompt)?;
    }

    Ok(())
}

/// Shows the conflicting files and asks whether to overwrite them.
pub(crate) fn confirm_overwrite(
    plan: &Plan,
    stdout: &mut (impl Write + ?Sized),
) -> Result<bool, Error> {
    let conflicts = plan.conflicts();
    let _ = writeln!(
        stdout,
        "{} file(s) differ from the standard:",
        conflicts.len()
    );
    for path in &conflicts {
        let _ = writeln!(stdout, "  {path}");
    }

    let p = InquirePrompter;
    p.confirm("Overwrite them?", false).map_err(map_prompt)
}

fn map_prompt(err: ailura_core::PromptError) -> Error {
    match err {
        ailura_core::PromptError::Cancelled => Error::Prompt("cancelled".to_string()),
        ailura_core::PromptError::NoTerminal => Error::NoTerminal,
        ailura_core::PromptError::Other(s) => Error::Prompt(s),
    }
}
