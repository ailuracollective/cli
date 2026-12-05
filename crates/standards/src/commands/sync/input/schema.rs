use cli_core::Field;

/// Canonical field schemas for `standards sync`.
pub fn fields() -> Vec<Field> {
    vec![
        Field::text("repo")
            .positional()
            .description("GitHub repository to sync labels into, as owner/name"),
        Field::boolean("dry_run")
            .flag("dry-run")
            .description("Show the full plan without changing any remote labels"),
        Field::boolean("all")
            .flag("all")
            .description("Also sync core manifest labels that have no `[Ailura]` marker"),
        Field::boolean("delete_unmanaged")
            .flag("delete-unmanaged")
            .description("Permanently delete remote labels outside the managed set"),
        Field::boolean("yes")
            .flag("yes")
            .description("Confirm permanent deletion for non-interactive runs")
            .depends_on(&["delete_unmanaged"]),
        Field::boolean("force")
            .flag("force")
            .description(
                "Bypass the deletion threshold; never bypasses protected patterns or confirmation",
            )
            .depends_on(&["delete_unmanaged"]),
        Field::text("keep").flag("keep").description(
            "Protect additional remote labels from deletion; repeatable and case-insensitive",
        ),
        Field::boolean("interactive")
            .flag("interactive")
            .alias("i")
            .description("Force interactive prompts")
            .negative_flag("non-interactive"),
        Field::text("target")
            .flag("target")
            .description("Resolve a mismatch between named and current origin"),
        Field::boolean("verbose").flag("verbose").description(
            "Print per-label origin, override, drop, case-mismatch, and operation detail",
        ),
    ]
}

/// Build clap args for sync from the canonical schema (single source of truth).
pub fn augment_args(mut cmd: clap::Command) -> clap::Command {
    for f in fields() {
        match f.id {
            "repo" => {
                cmd = cmd.arg(
                    clap::Arg::new("repo")
                        .value_name("OWNER/NAME")
                        .help(f.description),
                );
            }
            "dry_run" => {
                cmd = cmd.arg(clap::Arg::new("dry_run").long("dry-run").action(clap::ArgAction::SetTrue)
                    .help("Show the full plan without changing any remote labels. Dry runs still read remote labels to plan updates, case corrections, and deletions."));
            }
            "all" => {
                cmd = cmd.arg(
                    clap::Arg::new("all")
                        .long("all")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "delete_unmanaged" => {
                cmd = cmd.arg(clap::Arg::new("delete_unmanaged").long("delete-unmanaged").action(clap::ArgAction::SetTrue)
                    .help("DESTRUCTIVE: permanently delete remote labels outside the managed set. Confirmation is required only when at least one deletion is planned. Use --dry-run first. Protected labels are never deleted."));
            }
            "yes" => {
                cmd = cmd.arg(clap::Arg::new("yes").long("yes").requires("delete_unmanaged").action(clap::ArgAction::SetTrue).help("Confirm permanent deletion for scripts and other non-interactive runs."));
            }
            "force" => {
                cmd = cmd.arg(
                    clap::Arg::new("force")
                        .long("force")
                        .requires("delete_unmanaged")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            "keep" => {
                cmd = cmd.arg(clap::Arg::new("keep").long("keep").value_name("PATTERN").action(clap::ArgAction::Append)
                    .help("Protect additional remote labels from deletion; repeatable and case-insensitive. PATTERN is an exact label name, a family prefix ending in `/`, or a trailing `*` glob."));
            }
            "interactive" => {
                cmd = cmd.arg(clap::Arg::new("non_interactive").long("non-interactive").visible_alias("ni")
                    .conflicts_with("interactive").action(clap::ArgAction::SetTrue)
                    .help("Never prompt; planned deletions require --yes and mismatches --target."));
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
            "target" => {
                cmd = cmd.arg(
                    clap::Arg::new("target")
                        .long("target")
                        .value_parser(clap::builder::EnumValueParser::<
                            crate::commands::sync::input::request::SyncTarget,
                        >::new())
                        .value_name("current|named")
                        .requires("repo")
                        .help(f.description),
                );
            }
            "verbose" => {
                cmd = cmd.arg(
                    clap::Arg::new("verbose")
                        .long("verbose")
                        .action(clap::ArgAction::SetTrue)
                        .help(f.description),
                );
            }
            _ => {}
        }
    }
    cmd
}

pub fn from_arg_matches(
    matches: &clap::ArgMatches,
) -> clap::error::Result<crate::commands::sync::input::request::SyncRequest> {
    Ok(crate::commands::sync::input::request::SyncRequest {
        repo: matches.get_one::<String>("repo").cloned(),
        dry_run: matches.get_flag("dry_run"),
        all: matches.get_flag("all"),
        delete_unmanaged: matches.get_flag("delete_unmanaged"),
        yes: matches.get_flag("yes"),
        force: matches.get_flag("force"),
        keep: matches
            .get_many::<String>("keep")
            .map(|v| v.cloned().collect())
            .unwrap_or_default(),
        non_interactive: matches.get_flag("non_interactive"),
        interactive: matches.get_flag("interactive"),
        target: matches
            .get_one::<crate::commands::sync::input::request::SyncTarget>("target")
            .copied(),
        verbose: matches.get_flag("verbose"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cli_core::validate_alias;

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
}
