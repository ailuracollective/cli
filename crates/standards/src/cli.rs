use clap::Subcommand;

use crate::infrastructure::cache::Source;

pub use crate::commands::shared::scope::{DEFAULT_REPO, RefArgs, ScopeArgs};

/// The `standards` command group, read from a version of the remote repository.
#[derive(Debug)]
pub struct Standards {
    pub scope: ScopeArgs,
    pub command: Command,
}

impl clap::Args for Standards {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        let cmd = cmd
            .arg(
                clap::Arg::new("repo")
                    .long("repo")
                    .short('r')
                    .global(true)
                    .value_name("OWNER/NAME")
                    .help("Repository holding the standard, as `owner/name`."),
            )
            .arg(
                clap::Arg::new("branch")
                    .long("branch")
                    .short('b')
                    .global(true)
                    .action(clap::ArgAction::SetTrue)
                    .conflicts_with("rev")
                    .help("Read the current state of the default branch instead of the latest release."),
            )
            .arg(
                clap::Arg::new("rev")
                    .long("rev")
                    .visible_alias("rv")
                    .global(true)
                    .value_name("REF")
                    .help("Read an explicit tag or commit instead of the latest release."),
            );
        <Command as clap::Subcommand>::augment_subcommands(cmd)
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
}

impl clap::FromArgMatches for Standards {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        let scope = ScopeArgs::from_arg_matches(matches)?;
        let command = <Command as clap::FromArgMatches>::from_arg_matches(matches)?;
        Ok(Self { scope, command })
    }
    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        self.scope = ScopeArgs::from_arg_matches(matches)?;
        self.command = <Command as clap::FromArgMatches>::from_arg_matches(matches)?;
        Ok(())
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List the artifacts of the standard as they exist in that version.
    List,

    /// Print one artifact from the remote. A directory lists its entries.
    Show {
        /// Path inside the repository, for example `.github/labels.yml`.
        path: String,
    },

    /// List this repository's local or remote versions.
    ///
    /// Older cache entries without repository provenance are not reused.
    Versions(VersionsRequest),

    /// Adopt the standard here: install its artifacts and record the adoption.
    Init(InitRequest),

    /// Update an existing adoption while preserving local configuration and
    /// authorized deviations.
    Update(UpdateRequest),

    /// Finalize the adoption record after implementation and required
    /// adaptations are completed.
    Lock(LockRequest),

    /// Sync standard labels from the repository's final `.github/labels.yml`.
    ///
    /// By default, core `[Ailura]` labels and repository extensions are synced.
    /// Existing labels are updated in place. Remote labels are never deleted
    /// without `--delete-unmanaged` and confirmation.
    Sync(SyncRequest),
}

/// The command group and the mapping from its flags to the version policy.
impl Standards {
    pub fn repo(&self) -> &str {
        self.scope.repo()
    }

    pub fn source(&self) -> Source {
        match self.scope.source() {
            ailura_standard::domain::source::Source::LatestRelease => Source::LatestRelease,
            ailura_standard::domain::source::Source::Branch => Source::Branch,
            ailura_standard::domain::source::Source::Rev(v) => Source::Rev(v),
        }
    }

    /// Explicit flags win over the version pinned in the repository record.
    pub fn source_with(&self, pinned: Option<&str>) -> Source {
        match self.scope.source_with(pinned) {
            ailura_standard::domain::source::Source::LatestRelease => Source::LatestRelease,
            ailura_standard::domain::source::Source::Branch => Source::Branch,
            ailura_standard::domain::source::Source::Rev(v) => Source::Rev(v),
        }
    }
}

impl std::ops::Deref for Standards {
    type Target = ScopeArgs;
    fn deref(&self) -> &Self::Target {
        &self.scope
    }
}

/// Flags accepted by `standards versions`, as parsed from the command line.
#[derive(Debug, clap::Args)]
pub struct VersionsRequest {
    /// List the versions published on the remote instead of the local ones.
    #[arg(long, conflicts_with = "download")]
    pub remote: bool,

    /// Download a version: the number shown by `--remote`, or a tag.
    #[arg(long, value_name = "VERSION")]
    pub download: Option<String>,

    /// Re-resolve a stored reference instead of reusing it.
    ///
    /// A tag is immutable by convention, not by Git: one that was deleted and
    /// recreated still points, locally, to the commit this store already has.
    /// Use this after re-cutting a release.
    #[arg(long, requires = "download")]
    pub refresh: bool,
}

/// What the parsed flags actually mean. Commands consume this, never the flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionsIntent {
    Local,
    Remote,
    Download(String),
}

impl Command {
    pub fn supported_formats(&self) -> &'static [cli_core::OutputFormat] {
        match self {
            Command::Show { .. } => &[
                cli_core::OutputFormat::Human,
                cli_core::OutputFormat::Json,
                cli_core::OutputFormat::Raw,
            ],
            _ => &[cli_core::OutputFormat::Human, cli_core::OutputFormat::Json],
        }
    }
}

impl Standards {
    pub fn supported_formats(&self) -> &'static [cli_core::OutputFormat] {
        self.command.supported_formats()
    }
}

impl VersionsRequest {
    pub fn intent(&self) -> VersionsIntent {
        match (&self.download, self.remote) {
            (Some(version), _) => VersionsIntent::Download(version.clone()),
            (None, true) => VersionsIntent::Remote,
            (None, false) => VersionsIntent::Local,
        }
    }
}

/// Shared adoption input for init/update.
pub type InitRequest = crate::commands::inputs::adoption::AdoptionInput;
pub type UpdateRequest = crate::commands::inputs::adoption::AdoptionInput;

/// Flags accepted by `standards lock`.
#[derive(Debug, clap::Args)]
pub struct LockRequest {
    /// Repository whose adoption should be finalized.
    #[arg(long, value_name = "DIR", default_value = ".")]
    pub path: std::path::PathBuf,

    /// Show what would be written without touching anything.
    #[arg(long)]
    pub dry_run: bool,
}

impl clap::Args for SyncRequest {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        crate::commands::sync::input::schema::augment_args(cmd)
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        crate::commands::sync::input::schema::augment_args(cmd)
    }
}
impl clap::FromArgMatches for SyncRequest {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        crate::commands::sync::input::schema::from_arg_matches(matches)
    }
    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = crate::commands::sync::input::schema::from_arg_matches(matches)?;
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

#[cfg(test)]
mod tests {
    use super::{DEFAULT_REPO, Standards, VersionsIntent, VersionsRequest};
    use crate::infrastructure::cache::Source;

    #[test]
    fn versions_flags_collapse_into_one_intent() {
        let local = VersionsRequest {
            remote: false,
            download: None,
            refresh: false,
        };
        assert_eq!(local.intent(), VersionsIntent::Local);

        let remote = VersionsRequest {
            remote: true,
            download: None,
            refresh: false,
        };
        assert_eq!(remote.intent(), VersionsIntent::Remote);

        let download = VersionsRequest {
            remote: false,
            download: Some("2".to_string()),
            refresh: false,
        };
        assert_eq!(download.intent(), VersionsIntent::Download("2".to_string()));
    }

    fn standards(repo: Option<&str>, branch: bool, rev: Option<&str>) -> Standards {
        Standards {
            scope: super::ScopeArgs {
                repo: repo.map(str::to_string),
                branch,
                rev: rev.map(str::to_string),
            },
            command: super::Command::List,
        }
    }

    #[test]
    fn the_repository_defaults_to_the_canonical_one() {
        assert_eq!(standards(None, false, None).repo(), DEFAULT_REPO);
        assert_eq!(standards(Some("acme/std"), false, None).repo(), "acme/std");
    }

    #[test]
    fn delete_unmanaged_is_an_explicit_opt_in() {
        use clap::Parser;

        #[derive(clap::Parser)]
        struct TestCli {
            #[command(subcommand)]
            command: super::Command,
        }

        let plain = TestCli::try_parse_from(["test", "sync"]).expect("parse plain sync");
        let super::Command::Sync(request) = plain.command else {
            panic!("expected sync request");
        };
        assert!(!request.delete_unmanaged);

        let destructive = TestCli::try_parse_from(["test", "sync", "--delete-unmanaged"])
            .expect("parse destructive sync");
        let super::Command::Sync(request) = destructive.command else {
            panic!("expected sync request");
        };
        assert!(request.delete_unmanaged);
    }

    #[test]
    fn sync_help_marks_deletion_as_destructive() {
        use clap::CommandFactory;

        #[derive(clap::Parser)]
        struct TestCli {
            #[command(subcommand)]
            command: super::Command,
        }

        let mut command = TestCli::command();
        let sync = command.find_subcommand_mut("sync").expect("sync command");
        let help = sync.render_long_help().to_string();
        assert!(help.contains("--delete-unmanaged"), "{help}");
        assert!(help.contains("DESTRUCTIVE"), "{help}");
        assert!(help.contains(".github/labels.yml"), "{help}");
        assert!(help.contains("--yes"), "{help}");
        assert!(help.contains("--target"), "{help}");
        assert!(help.contains("--keep"), "{help}");
        assert!(help.contains("--force"), "{help}");
        assert!(help.contains("exact label name"), "{help}");
        assert!(help.contains("family prefix"), "{help}");
        assert!(help.contains("trailing `*` glob"), "{help}");
        assert!(help.contains("case-insensitive"), "{help}");
        assert!(
            help.contains("never bypasses protected patterns or confirmation"),
            "{help}"
        );
        assert!(help.contains("read remote labels"), "{help}");
        assert!(help.contains("no `[Ailura]` marker"), "{help}");
    }

    #[test]
    fn sync_flags_make_scripted_destructive_runs_explicit() {
        use clap::Parser;

        #[derive(clap::Parser)]
        struct TestCli {
            #[command(subcommand)]
            command: super::Command,
        }

        let parsed = TestCli::try_parse_from([
            "test",
            "sync",
            "acme/named",
            "--delete-unmanaged",
            "--yes",
            "--force",
            "--keep",
            "meta/",
            "--keep",
            "old-*",
            "--non-interactive",
            "--target",
            "named",
            "--verbose",
        ])
        .expect("parse scripted sync");
        let super::Command::Sync(request) = parsed.command else {
            panic!("expected sync request");
        };
        assert!(request.yes);
        assert!(request.force);
        assert_eq!(request.keep, vec!["meta/", "old-*"]);
        assert!(request.non_interactive);
        assert!(request.verbose);
        assert_eq!(request.target, Some(super::SyncTarget::Named));

        assert!(
            TestCli::try_parse_from(["test", "sync", "--yes"]).is_err(),
            "--yes must be tied to destructive deletion"
        );
        assert!(
            TestCli::try_parse_from(["test", "sync", "--force"]).is_err(),
            "--force must be tied to destructive deletion"
        );
    }

    #[test]
    fn an_explicit_reference_wins_over_the_pinned_one() {
        let pinned = Some("v1.0.0");

        assert_eq!(
            standards(None, false, None).source_with(pinned),
            Source::Rev("v1.0.0".to_string())
        );
        assert_eq!(
            standards(None, false, Some("v0.9.0")).source_with(pinned),
            Source::Rev("v0.9.0".to_string())
        );
        assert_eq!(
            standards(None, true, None).source_with(pinned),
            Source::Branch
        );
        assert_eq!(
            standards(None, false, None).source_with(None),
            Source::LatestRelease
        );
    }

    #[test]
    fn interactive_and_non_interactive_conflict() {
        use clap::Parser;
        #[derive(clap::Parser)]
        struct TestCli {
            #[command(subcommand)]
            command: super::Command,
        }
        assert!(TestCli::try_parse_from(["test", "init", "-i", "--non-interactive"]).is_err());
        assert!(TestCli::try_parse_from(["test", "init", "--interactive", "--ni"]).is_err());
    }

    #[test]
    fn positive_and_negative_boolean_conflict() {
        use clap::Parser;
        #[derive(clap::Parser)]
        struct TestCli {
            #[command(subcommand)]
            command: super::Command,
        }
        assert!(TestCli::try_parse_from(["test", "init", "--deploy", "--no-deploy"]).is_err());
        assert!(TestCli::try_parse_from(["test", "init", "--policy", "--no-policy"]).is_err());
    }

    #[test]
    fn ni_alias_and_i_short_work() {
        use clap::Parser;
        #[derive(clap::Parser)]
        struct TestCli {
            #[command(subcommand)]
            command: super::Command,
        }
        let p = TestCli::try_parse_from(["test", "sync", "--ni"]).expect("ni alias");
        let super::Command::Sync(r) = p.command else {
            panic!("sync")
        };
        assert!(r.non_interactive);
        let p = TestCli::try_parse_from(["test", "init", "-i"]).expect("i short");
        let super::Command::Init(r) = p.command else {
            panic!("init")
        };
        assert!(r.interactive);
    }
}
