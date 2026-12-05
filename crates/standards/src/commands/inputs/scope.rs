use crate::domain::source::Source;

/// The repository that holds the canonical standard.
pub const DEFAULT_REPO: &str = "ailuracollective/standards";

/// Branch/rev selection (no source repo field).
#[derive(Debug, Clone, Default)]
pub struct RefArgs {
    pub source_repo: Option<String>,
    pub branch: bool,
    pub rev: Option<String>,
}

impl clap::Args for RefArgs {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        cmd
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        cmd
    }
}
impl clap::FromArgMatches for RefArgs {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        Ok(Self {
            source_repo: matches
                .try_get_one::<String>("source_repo")
                .ok()
                .flatten()
                .cloned(),
            branch: matches
                .try_get_one::<bool>("branch")
                .ok()
                .flatten()
                .copied()
                .unwrap_or(false),
            rev: matches.try_get_one::<String>("rev").ok().flatten().cloned(),
        })
    }
    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl From<RefArgs> for ScopeArgs {
    fn from(r: RefArgs) -> Self {
        Self {
            repo: r.source_repo,
            branch: r.branch,
            rev: r.rev,
        }
    }
}

/// Shared source-selection scope for standards commands.
#[derive(Debug, Clone, Default)]
pub struct ScopeArgs {
    /// Repository holding the standard, as `owner/name`.
    pub repo: Option<String>,
    /// Read the current state of the default branch instead of the latest release.
    pub branch: bool,
    /// Read an explicit tag or commit instead of the latest release.
    pub rev: Option<String>,
}

impl clap::Args for ScopeArgs {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        // group declares repo/branch/rev as globals; subcommands inherit them.
        cmd
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        cmd
    }
}

impl clap::FromArgMatches for ScopeArgs {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        Ok(Self {
            repo: matches
                .try_get_one::<String>("source_repo")
                .ok()
                .flatten()
                .cloned(),
            branch: matches
                .try_get_one::<bool>("branch")
                .ok()
                .flatten()
                .copied()
                .unwrap_or(false),
            rev: matches.try_get_one::<String>("rev").ok().flatten().cloned(),
        })
    }
    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl ScopeArgs {
    /// Group-level global args.
    pub fn group_args() -> [clap::Arg; 3] {
        [
            clap::Arg::new("source_repo")
                .long("repo")
                .short('r')
                .global(true)
                .value_name("OWNER/NAME")
                .help("Repository holding the standard, as `owner/name`."),
            clap::Arg::new("branch")
                .long("branch")
                .short('b')
                .global(true)
                .action(clap::ArgAction::SetTrue)
                .conflicts_with("rev")
                .help(
                    "Read the current state of the default branch instead of the latest release.",
                ),
            clap::Arg::new("rev")
                .long("rev")
                .visible_alias("rv")
                .global(true)
                .value_name("REF")
                .help("Read an explicit tag or commit instead of the latest release."),
        ]
    }

    pub fn repo(&self) -> &str {
        self.repo.as_deref().unwrap_or(DEFAULT_REPO)
    }

    pub fn source(&self) -> Source {
        self.source_with(None)
    }

    /// Explicit flags win over the version pinned in the repository record.
    pub fn source_with(&self, pinned: Option<&str>) -> Source {
        if self.branch {
            Source::Branch
        } else if let Some(reference) = &self.rev {
            Source::Rev(reference.clone())
        } else if let Some(reference) = pinned {
            Source::Rev(reference.to_string())
        } else {
            Source::LatestRelease
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_repo_and_reference_precedence_are_preserved() {
        let mut scope = ScopeArgs::default();
        assert_eq!(scope.repo(), DEFAULT_REPO);
        assert_eq!(scope.source(), Source::LatestRelease);
        assert_eq!(
            scope.source_with(Some("v1.0.0")),
            Source::Rev("v1.0.0".into())
        );
        scope.repo = Some("acme/std".into());
        scope.rev = Some("v0.9.0".into());
        assert_eq!(scope.repo(), "acme/std");
        assert_eq!(
            scope.source_with(Some("v1.0.0")),
            Source::Rev("v0.9.0".into())
        );
        scope.rev = None;
        scope.branch = true;
        assert_eq!(scope.source_with(Some("v1.0.0")), Source::Branch);
    }
}
