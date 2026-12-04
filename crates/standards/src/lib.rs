use std::io::Write;
use std::process::ExitCode;

pub(crate) use cli::Standards;
mod cli;
pub mod commands;
pub use ailura_standard as standard;
pub use ailura_standard::RunContext;

#[cfg(test)]
mod test_support;

pub use cli::{
    Command, Command as Subcommand, DEFAULT_REPO, InitRequest, LockRequest, RefArgs, ScopeArgs,
    Standards as Group, SyncRequest, SyncTarget, UpdateRequest, VersionsIntent, VersionsRequest,
};

pub use ailura_versioning::github::GitHub;
pub use ailura_versioning::provision::Transport;
pub use ailura_versioning::snapshot::{Entry, Snapshot};
pub use ailura_versioning::source::Source;
pub use ailura_versioning::store::Store;
pub use standard::adoption::{Adoption, CodeownersMode};
pub use standard::config::{Config, FILE_NAMES};
pub use standard::labels::{
    AILURA_MARKER, CaseMismatch, DeleteReport, Label, LabelFailure, SyncAction, SyncReport,
    SyncedLabel,
};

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

impl From<ailura_versioning::Error> for Error {
    fn from(err: ailura_versioning::Error) -> Self {
        match err {
            ailura_versioning::Error::Repo { value } => Self::Repo { value },
            ailura_versioning::Error::NoRelease { repo } => Self::NoRelease { repo },
            ailura_versioning::Error::NoSuchVersion { repo, reference } => {
                Self::NoSuchVersion { repo, reference }
            }
            ailura_versioning::Error::NoVersionNumber {
                requested,
                available,
            } => Self::NoVersionNumber {
                requested,
                available,
            },
            ailura_versioning::Error::NoConfigHome => Self::NoConfigHome,
            ailura_versioning::Error::Remote(msg) => Self::Remote(msg),
            ailura_versioning::Error::NotFound { path } => Self::NotFound { path },
            ailura_versioning::Error::NotText { path } => Self::NotText { path },
            ailura_versioning::Error::Io(e) => Self::Io(e),
        }
    }
}

impl From<ailura_standard::labels::Error> for Error {
    fn from(err: ailura_standard::labels::Error) -> Self {
        match err {
            ailura_standard::labels::Error::LabelManifest { reason } => {
                Self::LabelManifest { reason }
            }
            ailura_standard::labels::Error::LabelLocal { reason } => Self::LabelLocal { reason },
            ailura_standard::labels::Error::LabelList { repo, reason } => {
                Self::LabelList { repo, reason }
            }
            ailura_standard::labels::Error::LabelOperationsFailed { count } => {
                Self::LabelOperationsFailed { count }
            }
            ailura_standard::labels::Error::Io(e) => Self::Io(e),
        }
    }
}

impl From<ailura_standard::Error> for Error {
    fn from(err: ailura_standard::Error) -> Self {
        match err {
            ailura_standard::Error::Repo { value } => Self::Repo { value },
            ailura_standard::Error::NoRelease { repo } => Self::NoRelease { repo },
            ailura_standard::Error::NoSuchVersion { repo, reference } => {
                Self::NoSuchVersion { repo, reference }
            }
            ailura_standard::Error::NoVersionNumber {
                requested,
                available,
            } => Self::NoVersionNumber {
                requested,
                available,
            },
            ailura_standard::Error::NoConfigHome => Self::NoConfigHome,
            ailura_standard::Error::Config { path, reason } => Self::Config { path, reason },
            ailura_standard::Error::LabelManifest { reason } => Self::LabelManifest { reason },
            ailura_standard::Error::LabelLocal { reason } => Self::LabelLocal { reason },
            ailura_standard::Error::LabelList { repo, reason } => Self::LabelList { repo, reason },
            ailura_standard::Error::LabelOperationsFailed { count } => {
                Self::LabelOperationsFailed { count }
            }
            ailura_standard::Error::DeletionThresholdExceeded {
                planned,
                limit,
                remote,
            } => Self::DeletionThresholdExceeded {
                planned,
                limit,
                remote,
            },
            ailura_standard::Error::DeleteConfirmationRequired => Self::DeleteConfirmationRequired,
            ailura_standard::Error::TargetMismatch { named, current } => {
                Self::TargetMismatch { named, current }
            }
            ailura_standard::Error::NoTargetRepo => Self::NoTargetRepo,
            ailura_standard::Error::NoTerminal => Self::NoTerminal,
            ailura_standard::Error::Prompt(s) => Self::Prompt(s),
            ailura_standard::Error::Owners { owner } => Self::Owners { owner },
            ailura_standard::Error::PolicyShape { keys } => Self::PolicyShape { keys },
            ailura_standard::Error::Conflicts { count } => Self::Conflicts { count },
            ailura_standard::Error::Remote(msg) => Self::Remote(msg),
            ailura_standard::Error::NotFound { path } => Self::NotFound { path },
            ailura_standard::Error::NotText { path } => Self::NotText { path },
            ailura_standard::Error::Io(e) => Self::Io(e),
        }
    }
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

pub fn execute(group: &Standards, ctx: &mut RunContext<'_>) -> Result<(), Error> {
    match &group.command {
        Command::List | Command::Show { .. } | Command::Versions(_) => Err(Error::Remote(
            "migrated command must be executed through the runtime".to_string(),
        )),
        Command::Init(request) => commands::init::run(group, request, ctx),
        Command::Update(request) => commands::update::run(group, request, ctx),
        Command::Lock(request) => commands::lock::run(group, request, ctx),
        Command::Sync(request) => commands::sync::run(group, request, ctx),
    }
}
