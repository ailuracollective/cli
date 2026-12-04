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
                // `i` is reserved for interactive (owned). Any other reserved alias is a bug.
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
