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
    Command as Subcommand, DEFAULT_REPO, InitRequest, Standards as Group, SyncRequest, SyncTarget,
    VersionsIntent, VersionsRequest,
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

/// Entry point: one arm per user capability, nothing else.
pub fn run(group: Standards, stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode {
    match execute(&group, stdout) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => fail(&err, stderr),
    }
}

fn execute(group: &Standards, stdout: &mut impl Write) -> Result<(), Error> {
    match &group.command {
        Command::List => commands::artifacts::list(group, stdout),
        Command::Show { path } => commands::artifacts::show(group, path, stdout),
        Command::Versions(request) => commands::versions::run(group, request, stdout),
        Command::Init(request) => commands::init::run(group, request, stdout),
        Command::Update(request) => commands::update::run(group, request, stdout),
        Command::Lock(request) => commands::lock::run(group, request, stdout),
        Command::Sync(request) => commands::sync::run(group, request, stdout),
    }
}

fn fail(err: &Error, stderr: &mut impl Write) -> ExitCode {
    let _ = writeln!(stderr, "error: {err}");
    ExitCode::FAILURE
}
