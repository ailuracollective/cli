use std::io::{IsTerminal, Write};

use cli_core::{InquirePrompter, Prompter};

use crate::Error;
use crate::commands::init::input::owners;
use crate::infrastructure::workspace::filesystem::Plan;
use crate::standard::adoption::Adoption;
use crate::standard::domain::adoption::{AdoptionInput, CodeownersDecision, Decision};

/// Asks every answer a flag did not already provide.
///
/// The only module that knows a prompt exists; [`crate::commands::init`] decides
/// what to do with the answers.
pub(crate) fn ask_common(
    adoption: &mut Adoption,
    request: &crate::application::engine::CommonRequest,
    ask_version: bool,
) -> Result<(), Error> {
    // interactive mode already resolved by caller; this function is only called in interactive mode.
    if !std::io::stdin().is_terminal() {
        return Err(Error::NoTerminal);
    }

    let p = InquirePrompter;

    let mut input = AdoptionInput {
        codeowners: Decision::Absent,
        policy: Decision::Absent,
        status_comment: Decision::Absent,
        comment_author: Decision::Absent,
        comment_token: Decision::Absent,
        release: Decision::Absent,
        deploy: Decision::Absent,
        conventions: Decision::Absent,
    };

    if ask_version {
        adoption.version = p
            .text("Version of the standard to adopt:", Some(&adoption.version))
            .map_err(map_prompt)?;
    }

    let current = adoption.to_domain();
    if !request.no_codeowners && request.codeowners.is_empty() {
        let (cursor, existing) = match &current.codeowners {
            CodeownersDecision::Owners(owners) => (1, owners.join(", ")),
            CodeownersDecision::Skip => (2, String::new()),
            CodeownersDecision::Keep => (0, String::new()),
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

        input.codeowners = Decision::Set(match choice {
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
                CodeownersDecision::Owners(parsed)
            }
            2 => CodeownersDecision::Skip,
            _ => CodeownersDecision::Keep,
        });
    }

    if !request.policy && !request.no_policy {
        input.policy = Decision::Set(
            p.confirm(
                "Install the policy gate (.github/workflows/policy.yml)?",
                current.policy,
            )
            .map_err(map_prompt)?,
        );
    }
    if !request.status_comment && !request.no_status_comment {
        input.status_comment = Decision::Set(
            p.confirm(
                "Enable the pull-request status comment? It needs a token secret.",
                current.status_comment,
            )
            .map_err(map_prompt)?,
        );
    }
    if !request.release && !request.no_release {
        input.release = Decision::Set(
            if p.confirm(
                "Use Release Please for versioning and changelogs?",
                adoption.uses_release_please(),
            )
            .map_err(map_prompt)?
            {
                "release-please".to_string()
            } else {
                "none".to_string()
            },
        );
    }
    if !request.deploy && !request.no_deploy {
        input.deploy = Decision::Set(
            p.confirm("Record that this repository deploys?", current.deploy)
                .map_err(map_prompt)?,
        );
    }
    if !request.conventions && !request.no_conventions {
        input.conventions = Decision::Set(
            p.confirm(
                "Copy the organization conventions when missing?",
                current.conventions,
            )
            .map_err(map_prompt)?,
        );
    }

    adoption.apply_input(input);
    Ok(())
}

/// Shows the conflicting files and asks whether to overwrite them.
#[allow(dead_code)]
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

fn map_prompt(err: cli_core::PromptError) -> Error {
    match err {
        cli_core::PromptError::Cancelled => Error::Prompt("cancelled".to_string()),
        cli_core::PromptError::NoTerminal => Error::NoTerminal,
        cli_core::PromptError::Other(s) => Error::Prompt(s),
    }
}
