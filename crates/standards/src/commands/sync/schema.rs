use ailura_core::Field;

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
            .description("Also sync core manifest labels that have no [Ailura] marker"),
        Field::boolean("delete_unmanaged")
            .flag("delete-unmanaged")
            .description("Permanently delete remote labels outside the managed set"),
        Field::boolean("yes")
            .flag("yes")
            .description("Confirm permanent deletion for non-interactive runs")
            .depends_on(&["delete_unmanaged"]),
        Field::boolean("force")
            .flag("force")
            .description("Bypass the deletion threshold")
            .depends_on(&["delete_unmanaged"]),
        Field::text("keep")
            .flag("keep")
            .description("Protect additional remote labels from deletion"),
        Field::boolean("interactive")
            .flag("interactive")
            .alias("i")
            .description("Force interactive prompts")
            .negative_flag("non-interactive"),
        Field::text("target")
            .flag("target")
            .description("Resolve mismatch between named and current origin"),
        Field::boolean("verbose")
            .flag("verbose")
            .description("Print per-label detail"),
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
                if alias == "i" && f.id == "interactive" {
                    continue;
                }
                validate_alias(alias, &canonical_refs).unwrap();
            }
        }
    }
}
