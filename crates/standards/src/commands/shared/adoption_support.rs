use cli_core::{CommandContext, CommandError, OutputFormat};

use crate::Error;
use crate::application::adoption::{self, AdoptionPlan, HandoffSelection, PrepareInput};
use crate::commands::inputs::adoption::{AdoptionInput, HandoffChoice};
use crate::commands::shared::scope::ScopeArgs;

#[derive(clap::Args)]
pub struct AdoptionArgs {
    #[command(flatten)]
    pub scope: ScopeArgs,
    #[command(flatten)]
    pub input: AdoptionInput,
}

#[derive(Debug, Clone)]
pub struct AdoptionHandoff {
    pub(crate) selection: HandoffSelection,
    pub(crate) text: Option<String>,
}

impl Default for AdoptionHandoff {
    fn default() -> Self {
        Self {
            selection: HandoffSelection::None,
            text: None,
        }
    }
}

pub(crate) fn command_error_from(err: Error) -> CommandError {
    err.to_command_error()
}

pub(crate) fn emit_handoff(
    handoff: AdoptionHandoff,
    ctx: &mut CommandContext<'_>,
) -> CommandResult<()> {
    if handoff.selection == HandoffSelection::None {
        return Ok(());
    }
    let Some(text) = handoff.text else {
        let _ = writeln!(
            ctx.stderr,
            "the pinned revision ships no handoff prompt; see the installation guide for the manual steps"
        );
        return Ok(());
    };
    match handoff.selection {
        HandoffSelection::Clipboard => {
            if let Some(cb) = ctx.services.clipboard {
                match cb.copy(&text) {
                    Ok(()) => {
                        let _ = writeln!(ctx.stderr, "handoff prompt copied to the clipboard");
                        return Ok(());
                    }
                    Err(tried) => {
                        let _ = writeln!(
                            ctx.stderr,
                            "no clipboard writer ({tried}); the prompt follows"
                        );
                    }
                }
            }
            let _ = writeln!(ctx.stderr, "clipboard unavailable; the prompt follows");
            if ctx.format == OutputFormat::Json {
                let _ = writeln!(
                    ctx.stderr,
                    "handoff prompt available at docs/agent-handoff.md"
                );
            } else {
                let _ = write!(ctx.stdout, "\n{text}");
            }
            Ok(())
        }
        HandoffSelection::Console => {
            if ctx.format == OutputFormat::Json {
                let _ = writeln!(
                    ctx.stderr,
                    "handoff prompt available at docs/agent-handoff.md"
                );
            } else {
                let _ = write!(ctx.stdout, "\n{text}");
            }
            Ok(())
        }
        HandoffSelection::None => Ok(()),
    }
}

pub(crate) fn prepare_adoption(
    _command: &'static str,
    scope: &ScopeArgs,
    input: &AdoptionInput,
    ctx: &mut CommandContext<'_>,
    workspace: &dyn crate::application::adoption::WorkspacePort,
    source_port: &dyn crate::application::adoption::SourcePort,
) -> CommandResult<AdoptionPlan> {
    let mode = cli_core::resolve_mode(
        input.interactive,
        input.non_interactive,
        ctx.services.is_tty,
    )
    .map_err(|e| CommandError::invalid_usage(e.to_string()))?;

    let root = &input.path;
    let existing = adoption::load_existing(workspace, root).map_err(command_error_from)?;

    let repo =
        ailura_standard::adoption::resolve_repo(scope.repo.as_deref(), &existing.legacy_config);
    let mut adoption_state = if let Some(ref lm) = existing.loaded_manifest {
        let mut a =
            ailura_standard::adoption::Adoption::from_config(&existing.legacy_config, &repo);
        a.repo = repo.clone();
        if let Some(v) = &lm.manifest.source.version {
            a.version = v.clone();
        }
        a.release = match lm.manifest.release.mode {
            ailura_standard::manifest::ReleaseMode::Disabled => "none".to_string(),
            _ => "release-please".to_string(),
        };
        a.deploy = lm.manifest.deploy.enabled;
        a
    } else {
        ailura_standard::adoption::Adoption::from_config(&existing.legacy_config, &repo)
    };

    let (source_kind, selector, _pinned) =
        adoption::resolve_source_kind(scope, &adoption_state, existing.loaded_manifest.as_ref());
    let ask_version = scope.rev.is_none() && !scope.branch;
    let mut decisions = ailura_standard::domain::adoption::AdoptionInput {
        codeowners: ailura_standard::domain::adoption::Decision::Absent,
        policy: ailura_standard::domain::adoption::Decision::Absent,
        status_comment: ailura_standard::domain::adoption::Decision::Absent,
        comment_author: ailura_standard::domain::adoption::Decision::Absent,
        comment_token: ailura_standard::domain::adoption::Decision::Absent,
        release: ailura_standard::domain::adoption::Decision::Absent,
        deploy: ailura_standard::domain::adoption::Decision::Absent,
        conventions: ailura_standard::domain::adoption::Decision::Absent,
    };

    let mut prompted_handoff: Option<HandoffSelection> = None;
    if mode == cli_core::InteractionMode::Interactive {
        prompted_handoff =
            resolve_prompts(&mut adoption_state, input, ask_version, ctx, &mut decisions)?;
    }

    resolve_flags(input, &mut decisions).map_err(command_error_from)?;

    let final_source = if scope.branch {
        crate::application::sources::SourceKind::Branch
    } else if let Some(rev) = &scope.rev {
        crate::application::sources::SourceKind::Rev(rev.clone())
    } else if mode == cli_core::InteractionMode::Interactive
        && ask_version
        && !adoption_state.version.is_empty()
    {
        crate::application::sources::SourceKind::Rev(adoption_state.version.clone())
    } else {
        source_kind
    };

    let (snapshot, resolved_reference, resolved_commit) =
        adoption::resolve_source(source_port, &repo, &final_source, input.dry_run)
            .map_err(command_error_from)?;

    let handoff = resolve_handoff(input, mode, prompted_handoff);
    let snapshot_content = workspace
        .load_snapshot_content(&snapshot, handoff)
        .map_err(command_error_from)?;

    let prepare = PrepareInput {
        path: root.clone(),
        repo,
        source: final_source,
        selector,
        decisions,
        dry_run: input.dry_run,
        force: input.force,
        handoff,
        version_explicit: !ask_version,
    };

    adoption::prepare(
        workspace,
        prepare,
        &existing,
        &snapshot,
        &snapshot_content,
        resolved_reference,
        resolved_commit,
    )
    .map_err(command_error_from)
}

fn resolve_handoff(
    input: &AdoptionInput,
    mode: cli_core::InteractionMode,
    prompted: Option<HandoffSelection>,
) -> HandoffSelection {
    if let Some(choice) = input.handoff {
        return match choice {
            HandoffChoice::Console => HandoffSelection::Console,
            HandoffChoice::Clipboard => HandoffSelection::Clipboard,
            HandoffChoice::None => HandoffSelection::None,
        };
    }
    if input.no_handoff {
        return HandoffSelection::None;
    }
    if input.clipboard {
        return HandoffSelection::Clipboard;
    }
    if let Some(p) = prompted {
        return p;
    }
    if mode == cli_core::InteractionMode::NonInteractive {
        return HandoffSelection::Console;
    }
    HandoffSelection::Console
}

fn resolve_prompts(
    adoption: &mut ailura_standard::adoption::Adoption,
    input: &AdoptionInput,
    ask_version: bool,
    ctx: &mut CommandContext<'_>,
    decisions: &mut ailura_standard::domain::adoption::AdoptionInput,
) -> CommandResult<Option<HandoffSelection>> {
    let prompter = ctx.services.prompter.ok_or_else(|| {
        CommandError::runtime("prompt_unavailable", "interactive mode requires a prompter")
    })?;

    if ask_version {
        let v = prompter
            .text("Version of the standard to adopt:", Some(&adoption.version))
            .map_err(map_prompt_err)?;
        adoption.version = v;
    }

    let current = adoption.to_domain();
    if !input.no_codeowners && !input.keep_codeowners && input.codeowners.is_empty() {
        let (cursor, existing) = match &current.codeowners {
            ailura_standard::domain::adoption::CodeownersDecision::Owners(owners) => {
                (1, owners.join(", "))
            }
            ailura_standard::domain::adoption::CodeownersDecision::Skip => (2, String::new()),
            ailura_standard::domain::adoption::CodeownersDecision::Keep => (0, String::new()),
        };
        let choice = prompter
            .select(
                "CODEOWNERS:",
                &[
                    "keep the existing file",
                    "generate it for the adopted artifacts",
                    "do not write it",
                ],
                cursor,
            )
            .map_err(map_prompt_err)?;
        decisions.codeowners = ailura_standard::domain::adoption::Decision::Set(match choice {
            1 => {
                let raw = prompter
                    .text(
                        "Owners (comma separated):",
                        if existing.is_empty() {
                            None
                        } else {
                            Some(&existing)
                        },
                    )
                    .map_err(map_prompt_err)?;
                let parsed = split_owners(&raw);
                validate_owners(&parsed).map_err(command_error_from)?;
                ailura_standard::domain::adoption::CodeownersDecision::Owners(parsed)
            }
            2 => ailura_standard::domain::adoption::CodeownersDecision::Skip,
            _ => ailura_standard::domain::adoption::CodeownersDecision::Keep,
        });
    }

    if !input.policy && !input.no_policy {
        decisions.policy = ailura_standard::domain::adoption::Decision::Set(
            prompter
                .confirm(
                    "Install the policy gate (.github/workflows/policy.yml)?",
                    current.policy,
                )
                .map_err(map_prompt_err)?,
        );
    }
    if !input.status_comment && !input.no_status_comment {
        decisions.status_comment = ailura_standard::domain::adoption::Decision::Set(
            prompter
                .confirm(
                    "Enable the pull-request status comment? It needs a token secret.",
                    current.status_comment,
                )
                .map_err(map_prompt_err)?,
        );
    }
    let status_enabled = match decisions.status_comment {
        ailura_standard::domain::adoption::Decision::Set(v) => v,
        ailura_standard::domain::adoption::Decision::Absent => current.status_comment,
    };
    if status_enabled {
        if input.comment_author.is_none() {
            let v = prompter
                .text("Comment author login:", Some(&current.comment_author))
                .map_err(map_prompt_err)?;
            decisions.comment_author = ailura_standard::domain::adoption::Decision::Set(v);
        }
        if input.comment_token.is_none() {
            let v = prompter
                .text(
                    "Comment token secret name (name, not value):",
                    Some(&current.comment_token),
                )
                .map_err(map_prompt_err)?;
            decisions.comment_token = ailura_standard::domain::adoption::Decision::Set(v);
        }
    }
    if !input.release && !input.no_release {
        let yes = prompter
            .confirm(
                "Use Release Please for versioning and changelogs?",
                current.uses_release_please(),
            )
            .map_err(map_prompt_err)?;
        decisions.release = ailura_standard::domain::adoption::Decision::Set(if yes {
            "release-please".into()
        } else {
            "none".into()
        });
    }
    if !input.deploy && !input.no_deploy {
        decisions.deploy = ailura_standard::domain::adoption::Decision::Set(
            prompter
                .confirm("Record that this repository deploys?", current.deploy)
                .map_err(map_prompt_err)?,
        );
    }
    if !input.conventions && !input.no_conventions {
        decisions.conventions = ailura_standard::domain::adoption::Decision::Set(
            prompter
                .confirm(
                    "Copy the organization conventions when missing?",
                    current.conventions,
                )
                .map_err(map_prompt_err)?,
        );
    }

    let mut prompted_handoff = None;
    if input.handoff.is_none() && !input.no_handoff && !input.clipboard {
        let idx = prompter
            .select(
                "The handoff prompt lists the work a literal copy cannot do:",
                &[
                    "show it in the console",
                    "copy it to the clipboard",
                    "do nothing",
                ],
                0,
            )
            .map_err(map_prompt_err)?;
        prompted_handoff = Some(match idx {
            1 => HandoffSelection::Clipboard,
            2 => HandoffSelection::None,
            _ => HandoffSelection::Console,
        });
    }

    Ok(prompted_handoff)
}

fn resolve_flags(
    input: &AdoptionInput,
    decisions: &mut ailura_standard::domain::adoption::AdoptionInput,
) -> Result<(), Error> {
    if input.no_codeowners {
        decisions.codeowners = ailura_standard::domain::adoption::Decision::Set(
            ailura_standard::domain::adoption::CodeownersDecision::Skip,
        );
    } else if input.keep_codeowners {
        decisions.codeowners = ailura_standard::domain::adoption::Decision::Set(
            ailura_standard::domain::adoption::CodeownersDecision::Keep,
        );
    } else if !input.codeowners.is_empty() {
        validate_owners(&input.codeowners)?;
        decisions.codeowners = ailura_standard::domain::adoption::Decision::Set(
            ailura_standard::domain::adoption::CodeownersDecision::Owners(input.codeowners.clone()),
        );
    }

    if input.policy {
        decisions.policy = ailura_standard::domain::adoption::Decision::Set(true);
    }
    if input.no_policy {
        decisions.policy = ailura_standard::domain::adoption::Decision::Set(false);
    }
    if input.status_comment {
        decisions.status_comment = ailura_standard::domain::adoption::Decision::Set(true);
    }
    if input.no_status_comment {
        decisions.status_comment = ailura_standard::domain::adoption::Decision::Set(false);
    }
    if let Some(v) = &input.comment_author {
        decisions.comment_author = ailura_standard::domain::adoption::Decision::Set(v.clone());
    }
    if let Some(v) = &input.comment_token {
        decisions.comment_token = ailura_standard::domain::adoption::Decision::Set(v.clone());
    }
    if input.release {
        decisions.release =
            ailura_standard::domain::adoption::Decision::Set("release-please".into());
    }
    if input.no_release {
        decisions.release = ailura_standard::domain::adoption::Decision::Set("none".into());
    }
    if input.deploy {
        decisions.deploy = ailura_standard::domain::adoption::Decision::Set(true);
    }
    if input.no_deploy {
        decisions.deploy = ailura_standard::domain::adoption::Decision::Set(false);
    }
    if input.conventions {
        decisions.conventions = ailura_standard::domain::adoption::Decision::Set(true);
    }
    if input.no_conventions {
        decisions.conventions = ailura_standard::domain::adoption::Decision::Set(false);
    }
    Ok(())
}

fn map_prompt_err(err: cli_core::PromptError) -> CommandError {
    match err {
        cli_core::PromptError::Cancelled => CommandError::new("cancelled", "cancelled", 1),
        cli_core::PromptError::NoTerminal => CommandError::new(
            "no_terminal",
            "no terminal attached: re-run with --non-interactive and explicit flags",
            1,
        ),
        cli_core::PromptError::Other(s) => CommandError::runtime("prompt_failed", s),
    }
}

fn split_owners(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .map(str::to_string)
        .collect()
}

fn validate_owners(owners: &[String]) -> Result<(), Error> {
    if owners.is_empty() {
        return Err(Error::Owners {
            owner: String::new(),
        });
    }
    for owner in owners {
        let valid = owner.starts_with('@') || owner.contains('@');
        if !valid {
            return Err(Error::Owners {
                owner: owner.clone(),
            });
        }
    }
    Ok(())
}

type CommandResult<T> = Result<T, CommandError>;
