use std::path::PathBuf;

use cli_core::{Authorization, CommandContext, PlannedCapabilities};
use serde::Serialize;

/// Shared adoption CLI input for `standards init` and `standards update`.
///
/// Owns clap arg definitions and parsing. Commands map this into application input.
#[derive(Debug, Clone, Default, Serialize)]
pub struct AdoptionInput {
    pub path: PathBuf,
    pub interactive: bool,
    pub non_interactive: bool,
    pub codeowners: Vec<String>,
    pub keep_codeowners: bool,
    pub no_codeowners: bool,
    pub policy: bool,
    pub no_policy: bool,
    pub status_comment: bool,
    pub no_status_comment: bool,
    pub comment_author: Option<String>,
    pub comment_token: Option<String>,
    pub release: bool,
    pub no_release: bool,
    pub deploy: bool,
    pub no_deploy: bool,
    pub conventions: bool,
    pub no_conventions: bool,
    pub dry_run: bool,
    pub force: bool,
    pub yes: bool,
    pub handoff: Option<HandoffChoice>,
    /// Historical alias: --clipboard
    pub clipboard: bool,
    /// Historical alias: --no-handoff
    pub no_handoff: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HandoffChoice {
    Console,
    Clipboard,
    None,
}

impl std::str::FromStr for HandoffChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "console" => Ok(Self::Console),
            "clipboard" => Ok(Self::Clipboard),
            "none" => Ok(Self::None),
            other => Err(format!(
                "invalid handoff '{other}': expected console, clipboard, or none"
            )),
        }
    }
}

impl std::fmt::Display for HandoffChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Console => f.write_str("console"),
            Self::Clipboard => f.write_str("clipboard"),
            Self::None => f.write_str("none"),
        }
    }
}

impl AdoptionInput {
    pub fn capabilities() -> PlannedCapabilities {
        PlannedCapabilities {
            dry_run: true,
            confirm: true,
            force: true,
        }
    }

    pub fn authorization(&self, ctx: &CommandContext<'_>) -> Authorization {
        Authorization {
            dry_run: self.dry_run,
            force: self.force,
            yes: self.yes,
            interactive: ctx.services.is_tty && !self.non_interactive,
        }
    }

    /// Resolve handoff choice. Explicit --handoff wins; then historical aliases.
    pub fn handoff_choice(&self) -> HandoffChoice {
        if let Some(choice) = self.handoff {
            return choice;
        }
        if self.no_handoff {
            return HandoffChoice::None;
        }
        if self.clipboard {
            return HandoffChoice::Clipboard;
        }
        // default: console in non-interactive, ask in interactive (resolved later)
        HandoffChoice::Console
    }

    pub fn augment_args(cmd: clap::Command) -> clap::Command {
        cmd.arg(
            clap::Arg::new("path")
                .long("path")
                .short('p')
                .value_name("DIR")
                .default_value(".")
                .help("Repository to initialize/update.")
                .value_parser(clap::value_parser!(PathBuf)),
        )
        .arg(
            clap::Arg::new("non_interactive")
                .long("non-interactive")
                .visible_alias("ni")
                .conflicts_with("interactive")
                .action(clap::ArgAction::SetTrue)
                .help("Ask nothing; take every decision from flags."),
        )
        .arg(
            clap::Arg::new("interactive")
                .long("interactive")
                .short('i')
                .conflicts_with("non_interactive")
                .action(clap::ArgAction::SetTrue)
                .help("Force interactive prompts when a terminal is attached."),
        )
        .arg(
            clap::Arg::new("codeowners")
                .long("codeowners")
                .short('c')
                .value_name("OWNERS")
                .value_delimiter(',')
                .action(clap::ArgAction::Append)
                .conflicts_with_all(["keep_codeowners", "no_codeowners"])
                .help("CODEOWNERS owners, comma separated."),
        )
        .arg(
            clap::Arg::new("keep_codeowners")
                .long("keep-codeowners")
                .conflicts_with_all(["codeowners", "no_codeowners"])
                .action(clap::ArgAction::SetTrue)
                .help("Keep the existing CODEOWNERS file."),
        )
        .arg(
            clap::Arg::new("no_codeowners")
                .long("no-codeowners")
                .conflicts_with_all(["codeowners", "keep_codeowners"])
                .action(clap::ArgAction::SetTrue)
                .help("Never write CODEOWNERS."),
        )
        .arg(
            clap::Arg::new("policy")
                .long("policy")
                .conflicts_with("no_policy")
                .action(clap::ArgAction::SetTrue)
                .help("Install the policy gate."),
        )
        .arg(
            clap::Arg::new("no_policy")
                .long("no-policy")
                .conflicts_with("policy")
                .action(clap::ArgAction::SetTrue)
                .help("Do not install the policy gate."),
        )
        .arg(
            clap::Arg::new("status_comment")
                .long("status-comment")
                .conflicts_with("no_status_comment")
                .action(clap::ArgAction::SetTrue)
                .help("Enable the pull-request status comment."),
        )
        .arg(
            clap::Arg::new("no_status_comment")
                .long("no-status-comment")
                .conflicts_with("status_comment")
                .action(clap::ArgAction::SetTrue)
                .help("Disable the pull-request status comment."),
        )
        .arg(
            clap::Arg::new("comment_author")
                .long("comment-author")
                .value_name("LOGIN")
                .help("Login that posts the status comment."),
        )
        .arg(
            clap::Arg::new("comment_token")
                .long("comment-token")
                .value_name("SECRET_NAME")
                .help("Name of the repository secret holding the comment token (name, not value)."),
        )
        .arg(
            clap::Arg::new("release")
                .long("release")
                .conflicts_with("no_release")
                .action(clap::ArgAction::SetTrue)
                .help("Record that the repository uses Release Please."),
        )
        .arg(
            clap::Arg::new("no_release")
                .long("no-release")
                .conflicts_with("release")
                .action(clap::ArgAction::SetTrue)
                .help("Record that the repository does not use Release Please."),
        )
        .arg(
            clap::Arg::new("deploy")
                .long("deploy")
                .conflicts_with("no_deploy")
                .action(clap::ArgAction::SetTrue)
                .help("Record that the repository deploys."),
        )
        .arg(
            clap::Arg::new("no_deploy")
                .long("no-deploy")
                .conflicts_with("deploy")
                .action(clap::ArgAction::SetTrue)
                .help("Record that the repository does not deploy."),
        )
        .arg(
            clap::Arg::new("conventions")
                .long("conventions")
                .conflicts_with("no_conventions")
                .action(clap::ArgAction::SetTrue)
                .help("Copy the organization conventions."),
        )
        .arg(
            clap::Arg::new("no_conventions")
                .long("no-conventions")
                .conflicts_with("conventions")
                .action(clap::ArgAction::SetTrue)
                .help("Do not copy the organization conventions."),
        )
        .arg(
            clap::Arg::new("dry_run")
                .long("dry-run")
                .short('d')
                .action(clap::ArgAction::SetTrue)
                .help("Show what would be written without touching anything."),
        )
        .arg(
            clap::Arg::new("force")
                .long("force")
                .short('f')
                .action(clap::ArgAction::SetTrue)
                .help("Overwrite files that differ from the standard."),
        )
        .arg(
            clap::Arg::new("yes")
                .long("yes")
                .short('y')
                .action(clap::ArgAction::SetTrue)
                .help("Skip confirmation prompts."),
        )
        .arg(
            clap::Arg::new("handoff")
                .long("handoff")
                .value_name("MODE")
                .value_parser(["console", "clipboard", "none"])
                .help("How to deliver the handoff prompt: console, clipboard, or none."),
        )
        // Historical aliases
        .arg(
            clap::Arg::new("clipboard")
                .long("clipboard")
                .action(clap::ArgAction::SetTrue)
                .help("Historical alias: copy the handoff prompt to the clipboard."),
        )
        .arg(
            clap::Arg::new("no_handoff")
                .long("no-handoff")
                .action(clap::ArgAction::SetTrue)
                .help("Historical alias: do not offer the handoff prompt."),
        )
    }

    pub fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        let handoff = matches
            .get_one::<String>("handoff")
            .map(|s| s.parse::<HandoffChoice>())
            .transpose()
            .map_err(|e: String| clap::Error::raw(clap::error::ErrorKind::InvalidValue, e))?;
        Ok(Self {
            path: matches
                .get_one::<PathBuf>("path")
                .cloned()
                .unwrap_or_else(|| PathBuf::from(".")),
            interactive: matches.get_flag("interactive"),
            non_interactive: matches.get_flag("non_interactive"),
            codeowners: matches
                .get_many::<String>("codeowners")
                .map(|v| v.cloned().collect())
                .unwrap_or_default(),
            keep_codeowners: matches.get_flag("keep_codeowners"),
            no_codeowners: matches.get_flag("no_codeowners"),
            policy: matches.get_flag("policy"),
            no_policy: matches.get_flag("no_policy"),
            status_comment: matches.get_flag("status_comment"),
            no_status_comment: matches.get_flag("no_status_comment"),
            comment_author: matches.get_one::<String>("comment_author").cloned(),
            comment_token: matches.get_one::<String>("comment_token").cloned(),
            release: matches.get_flag("release"),
            no_release: matches.get_flag("no_release"),
            deploy: matches.get_flag("deploy"),
            no_deploy: matches.get_flag("no_deploy"),
            conventions: matches.get_flag("conventions"),
            no_conventions: matches.get_flag("no_conventions"),
            dry_run: matches.get_flag("dry_run"),
            force: matches.get_flag("force"),
            yes: matches.get_flag("yes"),
            handoff,
            clipboard: matches.get_flag("clipboard"),
            no_handoff: matches.get_flag("no_handoff"),
        })
    }
}

impl clap::Args for AdoptionInput {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
}

impl clap::FromArgMatches for AdoptionInput {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        Self::from_arg_matches(matches)
    }
    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(clap::Parser)]
    struct Wrap {
        #[command(flatten)]
        input: AdoptionInput,
    }

    #[test]
    fn historical_aliases_parse() {
        let w =
            Wrap::try_parse_from(["t", "--ni", "--clipboard", "-p", ".", "-c", "@a,@b"]).unwrap();
        assert!(w.input.non_interactive);
        assert!(w.input.clipboard);
        assert_eq!(w.input.path, std::path::PathBuf::from("."));
        assert_eq!(w.input.codeowners, vec!["@a".to_string(), "@b".to_string()]);
    }

    #[test]
    fn no_handoff_alias_parses() {
        let w = Wrap::try_parse_from(["t", "--no-handoff"]).unwrap();
        assert!(w.input.no_handoff);
        assert_eq!(w.input.handoff_choice(), HandoffChoice::None);
    }

    #[test]
    fn handoff_option_wins_and_values_parse() {
        let w = Wrap::try_parse_from(["t", "--handoff", "clipboard"]).unwrap();
        assert_eq!(w.input.handoff, Some(HandoffChoice::Clipboard));
        let w = Wrap::try_parse_from(["t", "--handoff", "console"]).unwrap();
        assert_eq!(w.input.handoff, Some(HandoffChoice::Console));
        let w = Wrap::try_parse_from(["t", "--handoff", "none"]).unwrap();
        assert_eq!(w.input.handoff, Some(HandoffChoice::None));
    }

    #[test]
    fn explicit_false_flags_parse() {
        let w = Wrap::try_parse_from([
            "t",
            "--no-policy",
            "--no-release",
            "--no-deploy",
            "--no-conventions",
            "--no-status-comment",
        ])
        .unwrap();
        assert!(w.input.no_policy);
        assert!(w.input.no_release);
        assert!(w.input.no_deploy);
        assert!(w.input.no_conventions);
        assert!(w.input.no_status_comment);
    }
}
