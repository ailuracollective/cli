use crate::version::source::Source;

/// Shared repository/source selection for standards commands.
#[derive(Debug, Clone, clap::Args)]
pub struct SourceArgs {
    /// Repository holding the standard, as `owner/name`.
    #[arg(long, global = true, value_name = "OWNER/NAME")]
    pub repo: Option<String>,

    /// Read the current state of the default branch instead of the latest release.
    #[arg(long, global = true, conflicts_with = "rev")]
    pub branch: bool,

    /// Read an explicit tag or commit instead of the latest release.
    #[arg(long, global = true, value_name = "REF")]
    pub rev: Option<String>,
}

impl SourceArgs {
    pub fn repo(&self) -> &str {
        self.repo.as_deref().unwrap_or(crate::DEFAULT_REPO)
    }

    pub fn source(&self) -> Source {
        self.source_with(None)
    }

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
