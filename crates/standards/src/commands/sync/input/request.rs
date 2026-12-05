use super::schema;

impl clap::Args for SyncRequest {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        schema::augment_args(cmd)
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        schema::augment_args(cmd)
    }
}
impl clap::FromArgMatches for SyncRequest {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        schema::from_arg_matches(matches)
    }
    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = schema::from_arg_matches(matches)?;
        Ok(())
    }
}
/// Which repository wins when an explicit name differs from the current origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum SyncTarget {
    /// Use the current origin repository.
    Current,
    /// Use the explicitly named repository.
    Named,
}

/// Flags accepted by `standards sync`.
#[derive(Debug, Clone)]
pub struct SyncRequest {
    /// GitHub repository to sync labels into, as `owner/name`.
    ///
    /// When omitted, resolved from the current repository's `origin` remote.
    pub repo: Option<String>,

    /// Show the full plan without changing any remote labels.
    ///
    /// Dry runs still read remote labels to plan updates, case corrections, and
    /// deletions. No confirmation or `--yes` is required for this read-only plan.
    pub dry_run: bool,

    /// Also sync core manifest labels that have no `[Ailura]` marker.
    ///
    /// The default syncs marked core labels and all extensions. This flag changes
    /// only the sync selection: every non-dropped core label and extension stays
    /// protected from `--delete-unmanaged` in either mode.
    pub all: bool,

    /// DESTRUCTIVE: permanently delete remote labels outside the managed set.
    ///
    /// The managed set contains every non-dropped core manifest label (with
    /// overrides) plus all extensions, including core labels not selected for
    /// synchronization. Confirmation is required only when at least one deletion
    /// is planned: interactive use asks, and non-interactive use requires `--yes`.
    /// Declining cancels without changing remote labels. Use `--dry-run` first.
    /// The standalone `ai` label and `ai/`, `factory/`, `release/`, and
    /// `autorelease*` families are always protected; `--keep` adds patterns.
    /// Deletion is blocked when planned > max(10, remote inventory / 5), unless
    /// `--force` is passed. The threshold never applies to a dry run.
    pub delete_unmanaged: bool,

    /// Confirm permanent deletion for scripts and other non-interactive runs.
    pub yes: bool,

    /// Bypass the deletion threshold; never bypasses protected patterns or confirmation.
    pub force: bool,

    /// Protect additional remote labels from deletion; repeatable and case-insensitive.
    ///
    /// PATTERN is an exact label name (`my-label`), a family prefix ending in `/`
    /// (`meta/`), or a trailing `*` glob (`old-*`). Matching is case-insensitive.
    /// Protected labels are excluded from deletion even with `--force`.
    pub keep: Vec<String>,

    /// Never prompt; planned deletions require `--yes` and mismatches `--target`.
    pub non_interactive: bool,

    /// Force interactive prompts when a terminal is attached.
    pub interactive: bool,

    /// Resolve a mismatch between OWNER/NAME and the current repository's origin.
    ///
    /// `current` uses the current origin; `named` uses the explicitly named repository.
    pub target: Option<SyncTarget>,

    /// Print per-label origin, override, drop, case-mismatch, and operation detail.
    pub verbose: bool,
}
