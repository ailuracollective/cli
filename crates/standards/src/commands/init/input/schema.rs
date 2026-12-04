use ailura_core::Field;

/// Canonical field schemas for `standards init/update`.
pub fn fields() -> Vec<Field> {
    vec![
        Field::path("path")
            .flag("path")
            .description("Repository to initialize/update")
            .default("."),
        Field::boolean("interactive")
            .flag("interactive")
            .alias("i")
            .description("Force interactive prompts")
            .negative_flag("non-interactive"),
        Field::text("codeowners")
            .flag("codeowners")
            .description("CODEOWNERS owners, comma separated"),
        Field::boolean("codeowners_enabled")
            .flag("codeowners")
            .negative_flag("no-codeowners")
            .description("Write CODEOWNERS"),
        Field::boolean("policy")
            .flag("policy")
            .negative_flag("no-policy")
            .prompt("Install the policy gate (.github/workflows/policy.yml)?")
            .description("Install the policy gate"),
        Field::boolean("status_comment")
            .flag("status-comment")
            .negative_flag("no-status-comment")
            .prompt("Enable the pull-request status comment? It needs a token secret.")
            .description("Enable pull-request status comment"),
        Field::text("comment_author")
            .flag("comment-author")
            .description("Login that posts the status comment")
            .default("AiluraKitty")
            .depends_on(&["status_comment"]),
        Field::secret("comment_token")
            .flag("comment-token")
            .description("Name of the repository secret holding the comment token")
            .default("AILURA_PR_COMPLIANCE_TOKEN")
            .depends_on(&["status_comment"]),
        Field::boolean("release")
            .flag("release")
            .negative_flag("no-release")
            .prompt("Use Release Please for versioning and changelogs?")
            .description("Record Release Please usage"),
        Field::boolean("deploy")
            .flag("deploy")
            .negative_flag("no-deploy")
            .prompt("Record that this repository deploys?")
            .description("Record deploy capability"),
        Field::boolean("conventions")
            .flag("conventions")
            .negative_flag("no-conventions")
            .prompt("Copy the organization conventions when missing?")
            .description("Copy organization conventions"),
        Field::boolean("dry_run")
            .flag("dry-run")
            .description("Show what would be written without touching anything"),
        Field::boolean("force")
            .flag("force")
            .description("Overwrite files that differ from the standard"),
        Field::boolean("clipboard")
            .flag("clipboard")
            .negative_flag("no-handoff")
            .description("Copy the handoff prompt to the clipboard"),
        Field::boolean("handoff")
            .flag("handoff")
            .negative_flag("no-handoff")
            .description("Offer handoff prompt"),
    ]
}

/// Build clap args for init/update from the canonical schema (single source of truth).
pub fn augment_args(mut cmd: clap::Command) -> clap::Command {
    for f in fields() {
        match f.id {
            // special cases
            "path" => {
                cmd = cmd.arg(
                    clap::Arg::new("path")
                        .long("path")
                        .value_name("DIR")
                        .default_value(".")
                        .help(f.description)
                        .value_parser(clap::value_parser!(std::path::PathBuf)),
                );
            }
            "interactive" => {
                cmd = cmd.arg(
                    clap::Arg::new("non_interactive")
                        .long("non-interactive")
                        .visible_alias("ni")
                        .conflicts_with("interactive")
                        .action(clap::ArgAction::SetTrue)
                        .help("Ask nothing; take every decision from flags."),
                );
                let mut a = clap::Arg::new("interactive")
                    .long("interactive")
                    .action(clap::ArgAction::SetTrue)
                    .conflicts_with("non_interactive")
                    .help(f.description);
                if let Some(alias) = f.alias {
                    a = a.short(alias.chars().next().unwrap());
                }
                cmd = cmd.arg(a);
            }
            "codeowners" => {
                cmd = cmd.arg(
                    clap::Arg::new("codeowners")
                        .long("codeowners")
                        .value_name("OWNERS")
                        .value_delimiter(',')
                        .action(clap::ArgAction::Append)
                        .help(f.description),
                );
            }
            "codeowners_enabled" => {
                cmd = cmd.arg(
                    clap::Arg::new("no_codeowners")
                        .long("no-codeowners")
                        .conflicts_with("codeowners")
                        .action(clap::ArgAction::SetTrue)
                        .help("Never write CODEOWNERS."),
                );
            }
            "policy" => {
                cmd = cmd.arg(
                    clap::Arg::new("no_policy")
                        .long("no-policy")
                        .conflicts_with("policy")
                        .action(clap::ArgAction::SetTrue)
                        .help("Do not install the policy gate."),
                );
                cmd = cmd.arg(
                    clap::Arg::new("policy")
                        .long("policy")
                        .conflicts_with("no_policy")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "status_comment" => {
                cmd = cmd.arg(
                    clap::Arg::new("status_comment")
                        .long("status-comment")
                        .conflicts_with("no_status_comment")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
                cmd = cmd.arg(
                    clap::Arg::new("no_status_comment")
                        .long("no-status-comment")
                        .conflicts_with("status_comment")
                        .action(clap::ArgAction::SetTrue)
                        .help("Disable the pull-request status comment."),
                );
            }
            "comment_author" => {
                cmd = cmd.arg(
                    clap::Arg::new("comment_author")
                        .long("comment-author")
                        .value_name("LOGIN")
                        .help(f.description),
                );
            }
            "comment_token" => {
                cmd = cmd.arg(
                    clap::Arg::new("comment_token")
                        .long("comment-token")
                        .value_name("SECRET")
                        .help(f.description),
                );
            }
            "release" => {
                cmd = cmd.arg(
                    clap::Arg::new("release")
                        .long("release")
                        .conflicts_with("no_release")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
                cmd = cmd.arg(
                    clap::Arg::new("no_release")
                        .long("no-release")
                        .conflicts_with("release")
                        .action(clap::ArgAction::SetTrue)
                        .help("Record that the repository does not use Release Please."),
                );
            }
            "deploy" => {
                cmd = cmd.arg(
                    clap::Arg::new("deploy")
                        .long("deploy")
                        .conflicts_with("no_deploy")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
                cmd = cmd.arg(
                    clap::Arg::new("no_deploy")
                        .long("no-deploy")
                        .conflicts_with("deploy")
                        .action(clap::ArgAction::SetTrue)
                        .help("Record that the repository does not deploy."),
                );
            }
            "conventions" => {
                cmd = cmd.arg(
                    clap::Arg::new("no_conventions")
                        .long("no-conventions")
                        .conflicts_with("conventions")
                        .action(clap::ArgAction::SetTrue)
                        .help("Do not copy the organization conventions."),
                );
                cmd = cmd.arg(
                    clap::Arg::new("conventions")
                        .long("conventions")
                        .conflicts_with("no_conventions")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "dry_run" => {
                cmd = cmd.arg(
                    clap::Arg::new("dry_run")
                        .long("dry-run")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "force" => {
                cmd = cmd.arg(
                    clap::Arg::new("force")
                        .long("force")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "clipboard" => {
                cmd = cmd.arg(
                    clap::Arg::new("clipboard")
                        .long("clipboard")
                        .conflicts_with("no_handoff")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "handoff" => {
                cmd = cmd.arg(
                    clap::Arg::new("no_handoff")
                        .long("no-handoff")
                        .action(clap::ArgAction::SetTrue)
                        .help("Do not offer the handoff prompt at the end of the run."),
                );
            }
            _ => {}
        }
    }
    cmd
}

pub fn from_arg_matches(
    matches: &clap::ArgMatches,
) -> clap::error::Result<crate::cli::InitRequest> {
    Ok(crate::cli::InitRequest {
        path: matches
            .get_one::<std::path::PathBuf>("path")
            .cloned()
            .unwrap_or_else(|| ".".into()),
        non_interactive: matches.get_flag("non_interactive"),
        interactive: matches.get_flag("interactive"),
        codeowners: matches
            .get_many::<String>("codeowners")
            .map(|v| v.cloned().collect())
            .unwrap_or_default(),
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
        clipboard: matches.get_flag("clipboard"),
        no_handoff: matches.get_flag("no_handoff"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ailura_core::validate_alias;

    #[test]
    fn schema_has_no_reserved_alias_collisions() {
        let canonical: Vec<String> = fields()
            .iter()
            .filter_map(|f| f.flag.map(str::to_string))
            .collect();
        let canonical_refs: Vec<&str> = canonical.iter().map(|s| s.as_str()).collect();
        for f in fields() {
            if let Some(alias) = f.alias {
                if alias == "i" && f.id == "interactive" {
                    continue;
                }
                validate_alias(alias, &canonical_refs).unwrap();
            }
        }
    }

    #[test]
    fn deploy_schema_matches_issue_example() {
        let f = fields().into_iter().find(|f| f.id == "deploy").unwrap();
        assert_eq!(f.flag, Some("deploy"));
        assert_eq!(f.negative_flag, Some("no-deploy"));
        assert_eq!(f.prompt, Some("Record that this repository deploys?"));
    }
}
