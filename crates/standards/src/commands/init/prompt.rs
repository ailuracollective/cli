use std::io::{IsTerminal, Write};

use inquire::{Confirm, Select, Text};

use crate::Error;
use crate::commands::init::owners;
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
    if !std::io::stdin().is_terminal() {
        return Err(Error::NoTerminal);
    }

    if ask_version {
        adoption.version = ask_text(
            Text::new("Version of the standard to adopt:").with_default(&adoption.version),
        )?;
    }

    if !request.no_codeowners && request.codeowners.is_empty() {
        let (cursor, existing) = match &adoption.codeowners {
            CodeownersMode::Owners(owners) => (1, owners.join(", ")),
            CodeownersMode::Skip => (2, String::new()),
            CodeownersMode::Keep => (0, String::new()),
        };

        let choice = ask_select(
            Select::new(
                "CODEOWNERS:",
                vec![
                    "keep the existing file",
                    "generate it for the adopted artifacts",
                    "do not write it",
                ],
            )
            .with_starting_cursor(cursor),
        )?;

        adoption.codeowners = match choice {
            "generate it for the adopted artifacts" => {
                let question = Text::new("Owners (comma separated):");
                let raw = if existing.is_empty() {
                    ask_text(question)?
                } else {
                    ask_text(question.with_default(&existing))?
                };
                let parsed = owners::split(&raw);
                owners::validate(&parsed)?;
                CodeownersMode::Owners(parsed)
            }
            "do not write it" => CodeownersMode::Skip,
            _ => CodeownersMode::Keep,
        };
    }

    if !request.no_policy {
        adoption.policy = ask_confirm(
            Confirm::new("Install the policy gate (.github/workflows/policy.yml)?")
                .with_default(adoption.policy),
        )?;
    }

    if !request.status_comment {
        adoption.status_comment = ask_confirm(
            Confirm::new("Enable the pull-request status comment? It needs a token secret.")
                .with_default(adoption.status_comment),
        )?;
    }

    if !request.release {
        adoption.release = if ask_confirm(
            Confirm::new("Use Release Please for versioning and changelogs?")
                .with_default(adoption.uses_release_please()),
        )? {
            "release-please".to_string()
        } else {
            "none".to_string()
        };
    }

    if !request.deploy {
        adoption.deploy = ask_confirm(
            Confirm::new("Record that this repository deploys?").with_default(adoption.deploy),
        )?;
    }

    if !request.no_conventions {
        adoption.conventions = ask_confirm(
            Confirm::new("Copy the organization conventions when missing?")
                .with_default(adoption.conventions),
        )?;
    }

    Ok(())
}

/// Shows the conflicting files and asks whether to overwrite them.
pub(crate) fn confirm_overwrite(plan: &Plan, stdout: &mut impl Write) -> Result<bool, Error> {
    let conflicts = plan.conflicts();
    let _ = writeln!(
        stdout,
        "{} file(s) differ from the standard:",
        conflicts.len()
    );
    for path in &conflicts {
        let _ = writeln!(stdout, "  {path}");
    }

    ask_confirm(Confirm::new("Overwrite them?").with_default(false))
}

fn ask_text(question: Text<'_, '_>) -> Result<String, Error> {
    question
        .prompt()
        .map_err(|err| Error::Prompt(err.to_string()))
}

fn ask_select(question: Select<'_, &'static str>) -> Result<&'static str, Error> {
    question
        .prompt()
        .map_err(|err| Error::Prompt(err.to_string()))
}

fn ask_confirm(question: Confirm<'_>) -> Result<bool, Error> {
    question
        .prompt()
        .map_err(|err| Error::Prompt(err.to_string()))
}
