use std::io::Write;
use std::process::ExitCode;

use cli::{Command, Standards};

mod cli;
mod commands;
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

/// Entry point: one arm per user capability, nothing else.
pub fn run(group: Standards, stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode {
    let mut ctx = RunContext {
        stdout,
        stderr,
        format: ailura_core::OutputFormat::Human,
        verbose: false,
    };
    match execute(&group, &mut ctx) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(ctx.stderr, "error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Context passed through standards command execution.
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

pub fn execute(group: &Standards, ctx: &mut RunContext<'_>) -> Result<(), Error> {
    match &group.command {
        Command::List => commands::artifacts::list(group, ctx),
        Command::Show { path } => commands::artifacts::show(group, path, ctx),
        Command::Versions(request) => commands::versions::run(group, request, ctx),
        Command::Init(request) => commands::init::run(group, request, ctx),
        Command::Update(request) => commands::update::run(group, request, ctx),
        Command::Lock(request) => commands::lock::run(group, request, ctx),
        Command::Sync(request) => commands::sync::run(group, request, ctx),
    }
}

/// Registers the Standards command group into the CLI registry.
///
/// This is the single exported registration function for the Standards module.
/// CLI composition calls this; it owns no per-command types.
/// TEMPORARY (#24, removal owner #11/#12): init/update/lock/sync are still
/// dispatched through the legacy raw adapter inside this group. list/show/versions
/// are migrated to typed commands.
pub fn register(registry: &mut ailura_core::Registry) -> Result<(), ailura_core::RegistrationError> {
    use ailura_core::{CommandContext, CommandError, CommandMetadata, OutputFormat};
    use clap::{ArgMatches, Args, FromArgMatches};

    let metadata = CommandMetadata::new(
        "standards",
        "Inspect the GitHub standard used across ailuracollective repositories.",
    )
    .with_aliases(&["s"]);

    let command = cli::Standards::augment_args(clap::Command::new("standards"))
        .disable_help_subcommand(true)
        .subcommand_required(true)
        .arg_required_else_help(true);

    fn handler(matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> Result<(), CommandError> {
        let group = cli::Standards::from_arg_matches(matches)
            .map_err(|err| CommandError::invalid_usage(err.to_string()))?;

        let supported = group.supported_formats();
        if !supported.contains(&ctx.format) {
            return Err(CommandError::invalid_usage(format!(
                "output format '{}' is not supported by this command",
                ctx.format.as_str()
            )));
        }

        let mut run_ctx = RunContext {
            stdout: ctx.stdout,
            stderr: ctx.stderr,
            format: ctx.format,
            verbose: ctx.verbose,
        };
        execute(&group, &mut run_ctx).map_err(|e| e.to_command_error())
    }

    registry.register_raw_with_formats(
        metadata,
        command,
        &[OutputFormat::Human, OutputFormat::Json, OutputFormat::Raw],
        handler,
    )?;
    Ok(())
}
