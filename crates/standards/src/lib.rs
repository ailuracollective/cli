use std::io::Write;

pub mod application;
mod cli;
mod commands;
mod infrastructure;
mod standard;
mod version;

#[cfg(test)]
mod test_support;

pub use cli::{
    Command as Subcommand, DEFAULT_REPO, InitRequest, LockRequest, Standards as Group, SyncRequest,
    SyncTarget, UpdateRequest, VersionsIntent, VersionsRequest,
};

pub use standard::adoption::{Adoption, CodeownersMode};
pub use standard::config::{Config, FILE_NAMES};
pub use standard::labels::{
    AILURA_MARKER, CaseMismatch, DeleteReport, Label, LabelFailure, SyncAction, SyncReport,
    SyncedLabel,
};
pub use version::github::GitHub;
pub use version::provision::Transport;
pub use version::snapshot::{Entry, Snapshot};
pub use version::source::Source;
pub use version::store::Store;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid repository '{value}': expected owner/name")]
    Repo { value: String },

    #[error(
        "no release found for {repo}: it may not exist, be private, or publish no release yet; use --branch for the current branch state"
    )]
    NoRelease { repo: String },

    #[error(
        "no such version on {repo}: {reference} (the repository may also be missing or private)"
    )]
    NoSuchVersion { repo: String, reference: String },

    #[error("no version number {requested}: {available} versions available")]
    NoVersionNumber { requested: usize, available: usize },

    #[error("cannot locate the config directory: neither XDG_CONFIG_HOME nor HOME is set")]
    NoConfigHome,

    #[error("{path} is not a valid standard record: {reason}")]
    Config { path: String, reason: String },

    #[error("label manifest is invalid: {reason}")]
    LabelManifest { reason: String },

    #[error("invalid .github/standards.local.yml: {reason}")]
    LabelLocal { reason: String },

    #[error("failed to list labels for {repo}: {reason}")]
    LabelList { repo: String, reason: String },

    #[error("{count} label operation(s) failed; see the failure details above")]
    LabelOperationsFailed { count: usize },

    #[error(
        "deletion safeguard: {planned} planned deletion(s) exceed the limit of {limit} for {remote} remote label(s); use --force to bypass the deletion threshold (protected labels are never deleted)"
    )]
    DeletionThresholdExceeded {
        planned: usize,
        limit: usize,
        remote: usize,
    },

    #[error(
        "--delete-unmanaged requires confirmation: re-run with --yes in non-interactive mode, or use --dry-run for a read-only plan"
    )]
    DeleteConfirmationRequired,

    #[error(
        "named repository '{named}' differs from current origin '{current}'; use --target current|named (named omits local config)"
    )]
    TargetMismatch { named: String, current: String },

    #[error(
        "no target repository: pass OWNER/NAME or run inside a git repository with a GitHub origin"
    )]
    NoTargetRepo,

    #[error("no terminal attached: re-run with --non-interactive and explicit flags")]
    NoTerminal,

    #[error("interactive prompt failed: {0}")]
    Prompt(String),

    #[error("'{owner}' is not a CODEOWNERS owner: use @user, @org/team or an email")]
    Owners { owner: String },

    #[error(
        "the standard's policy workflow no longer defines {keys}; update ailura before installing it"
    )]
    PolicyShape { keys: String },

    #[error("{count} file(s) differ from the standard; re-run with --force to overwrite them")]
    Conflicts { count: usize },

    #[error("remote request failed: {0}")]
    Remote(String),

    #[error("not found on the remote: {path}")]
    NotFound { path: String },

    #[error("{path} is not valid UTF-8 text")]
    NotText { path: String },

    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Repo { .. } => "invalid_repository",
            Self::NoRelease { .. } => "no_release",
            Self::NoSuchVersion { .. } => "version_not_found",
            Self::NoVersionNumber { .. } => "version_not_found",
            Self::NoConfigHome => "config_home_not_found",
            Self::Config { .. } => "invalid_config",
            Self::LabelManifest { .. } => "invalid_label_manifest",
            Self::LabelLocal { .. } => "invalid_label_config",
            Self::LabelList { .. } => "label_list_failed",
            Self::LabelOperationsFailed { .. } => "label_operation_failed",
            Self::DeletionThresholdExceeded { .. } => "deletion_threshold_exceeded",
            Self::DeleteConfirmationRequired => "confirmation_required",
            Self::TargetMismatch { .. } => "target_mismatch",
            Self::NoTargetRepo => "target_not_found",
            Self::NoTerminal => "no_terminal",
            Self::Prompt(_) => "prompt_failed",
            Self::Owners { .. } => "invalid_owners",
            Self::PolicyShape { .. } => "policy_shape_mismatch",
            Self::Conflicts { .. } => "conflicts",
            Self::Remote(_) => "remote_error",
            Self::NotFound { .. } => "not_found",
            Self::NotText { .. } => "not_text",
            Self::Io(_) => "io_error",
        }
    }

    pub fn exit_code(&self) -> u8 {
        1
    }

    pub fn to_command_error(&self) -> ailura_core::CommandError {
        ailura_core::CommandError::new(self.code(), self.to_string(), self.exit_code())
    }
}

/// Context passed through standards command execution.
/// TEMPORARY (#24, removal owner #11/#12): kept for init/update/lock/sync until migrated.
pub struct RunContext<'a> {
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
    pub format: ailura_core::OutputFormat,
    pub verbose: bool,
}

impl<'a> RunContext<'a> {
    pub fn json(&self) -> bool {
        self.format == ailura_core::OutputFormat::Json
    }
    pub fn raw(&self) -> bool {
        self.format == ailura_core::OutputFormat::Raw
    }
    pub fn human(&self) -> bool {
        self.format == ailura_core::OutputFormat::Human
    }
}

/// Registers the Standards command group into the CLI registry.
///
/// Single exported standards registration function. CLI composition calls this.
pub fn register(
    registry: &mut ailura_core::Registry,
) -> Result<(), ailura_core::RegistrationError> {
    register_with(
        registry,
        infrastructure::LiveSnapshotSource,
        infrastructure::LiveVersionSources,
    )
}

/// Registers Standards with injected ports (DI for tests/bootstrap).
pub fn register_with<S, V>(
    registry: &mut ailura_core::Registry,
    snapshot: S,
    versions: V,
) -> Result<(), ailura_core::RegistrationError>
where
    S: application::inspection::SnapshotSource + Send + Sync + Clone + 'static,
    V: application::sources::VersionSources + Send + Sync + Clone + 'static,
{
    use ailura_core::Group;

    let mut group = Group::new(
        "standards",
        "Inspect the GitHub standard used across ailuracollective repositories.",
    )
    .with_aliases(&["s"]);

    group.register(commands::list::ListCommand(snapshot.clone()))?;
    group.register(commands::show::ShowCommand(snapshot))?;
    group.register(commands::versions::VersionsCommand(versions))?;

    // TEMPORARY (#24, removal owner #11/#12): raw adapters for init/update/lock/sync.
    // #11 owns init/update migration; #12 owns lock/sync migration.
    register_legacy_init_update_lock_sync(&mut group)?;

    registry.register_group(group)?;
    Ok(())
}

/// TEMPORARY (#24, removal owner #11/#12): legacy raw adapters for init/update/lock/sync.
fn register_legacy_init_update_lock_sync(
    group: &mut ailura_core::Group,
) -> Result<(), ailura_core::RegistrationError> {
    use ailura_core::{CommandContext, CommandError, CommandMetadata, OutputFormat};
    use clap::ArgMatches;

    // init
    {
        let metadata = CommandMetadata::new("init", "Adopt the standard in this repository.")
            .with_aliases(&["i"]);
        let cmd = commands::init::schema::augment_args(clap::Command::new("init"))
            .arg(repo_arg())
            .arg(branch_arg())
            .arg(rev_arg())
            .disable_help_subcommand(true);
        fn handler(matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> Result<(), CommandError> {
            let request = commands::init::schema::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            let group = legacy_group_from_matches(matches);
            let mut run_ctx = RunContext {
                stdout: ctx.stdout,
                stderr: ctx.stderr,
                format: ctx.format,
                verbose: ctx.verbose,
            };
            commands::init::run(&group, &request, &mut run_ctx).map_err(|e| e.to_command_error())
        }
        group.register_raw(
            metadata,
            cmd,
            &[OutputFormat::Human, OutputFormat::Json],
            handler,
        )?;
    }
    // update
    {
        let metadata =
            CommandMetadata::new("update", "Update an existing adoption.").with_aliases(&["u"]);
        let cmd = commands::init::schema::augment_args(clap::Command::new("update"))
            .arg(repo_arg())
            .arg(branch_arg())
            .arg(rev_arg())
            .disable_help_subcommand(true);
        fn handler(matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> Result<(), CommandError> {
            let req = commands::init::schema::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            let request = cli::UpdateRequest {
                path: req.path,
                non_interactive: req.non_interactive,
                interactive: req.interactive,
                codeowners: req.codeowners,
                no_codeowners: req.no_codeowners,
                policy: req.policy,
                no_policy: req.no_policy,
                status_comment: req.status_comment,
                no_status_comment: req.no_status_comment,
                comment_author: req.comment_author,
                comment_token: req.comment_token,
                release: req.release,
                no_release: req.no_release,
                deploy: req.deploy,
                no_deploy: req.no_deploy,
                conventions: req.conventions,
                no_conventions: req.no_conventions,
                dry_run: req.dry_run,
                force: req.force,
                clipboard: req.clipboard,
                no_handoff: req.no_handoff,
            };
            let group = legacy_group_from_matches(matches);
            let mut run_ctx = RunContext {
                stdout: ctx.stdout,
                stderr: ctx.stderr,
                format: ctx.format,
                verbose: ctx.verbose,
            };
            commands::update::run(&group, &request, &mut run_ctx).map_err(|e| e.to_command_error())
        }
        group.register_raw(
            metadata,
            cmd,
            &[OutputFormat::Human, OutputFormat::Json],
            handler,
        )?;
    }
    // lock
    {
        let metadata =
            CommandMetadata::new("lock", "Finalize the adoption record.").with_aliases(&["l"]);
        let cmd = clap::Command::new("lock")
            .about("Finalize the adoption record.")
            .arg(
                clap::Arg::new("path")
                    .long("path")
                    .value_name("DIR")
                    .default_value(".")
                    .value_parser(clap::value_parser!(std::path::PathBuf)),
            )
            .arg(
                clap::Arg::new("dry_run")
                    .long("dry-run")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(repo_arg())
            .arg(branch_arg())
            .arg(rev_arg())
            .disable_help_subcommand(true);
        fn handler(matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> Result<(), CommandError> {
            let request = cli::LockRequest {
                path: matches
                    .get_one::<std::path::PathBuf>("path")
                    .cloned()
                    .unwrap_or_else(|| ".".into()),
                dry_run: matches.get_flag("dry_run"),
            };
            let group = legacy_group_from_matches(matches);
            let mut run_ctx = RunContext {
                stdout: ctx.stdout,
                stderr: ctx.stderr,
                format: ctx.format,
                verbose: ctx.verbose,
            };
            commands::lock::run(&group, &request, &mut run_ctx).map_err(|e| e.to_command_error())
        }
        group.register_raw(
            metadata,
            cmd,
            &[OutputFormat::Human, OutputFormat::Json],
            handler,
        )?;
    }
    // sync
    {
        let metadata = CommandMetadata::new("sync", "Sync standard labels.").with_aliases(&["sy"]);
        let cmd = commands::sync::schema::augment_args(clap::Command::new("sync"))
            .arg(repo_arg())
            .arg(branch_arg())
            .arg(rev_arg())
            .disable_help_subcommand(true);
        fn handler(matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> Result<(), CommandError> {
            let request = commands::sync::schema::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            let group = legacy_group_from_matches(matches);
            let mut run_ctx = RunContext {
                stdout: ctx.stdout,
                stderr: ctx.stderr,
                format: ctx.format,
                verbose: ctx.verbose,
            };
            commands::sync::run(&group, &request, &mut run_ctx).map_err(|e| e.to_command_error())
        }
        group.register_raw(
            metadata,
            cmd,
            &[OutputFormat::Human, OutputFormat::Json],
            handler,
        )?;
    }
    Ok(())
}

fn repo_arg() -> clap::Arg {
    clap::Arg::new("repo")
        .long("repo")
        .global(false)
        .value_name("OWNER/NAME")
}
fn branch_arg() -> clap::Arg {
    clap::Arg::new("branch")
        .long("branch")
        .global(false)
        .action(clap::ArgAction::SetTrue)
        .conflicts_with("rev")
}
fn rev_arg() -> clap::Arg {
    clap::Arg::new("rev")
        .long("rev")
        .global(false)
        .value_name("REF")
}

fn legacy_group_from_matches(matches: &clap::ArgMatches) -> cli::Standards {
    cli::Standards {
        repo: matches.get_one::<String>("repo").cloned(),
        branch: matches.get_flag("branch"),
        rev: matches.get_one::<String>("rev").cloned(),
        // TEMPORARY (#24, removal owner #11/#12): dummy command; init/update/lock/sync only read repo/source.
        command: cli::Command::List,
    }
}
