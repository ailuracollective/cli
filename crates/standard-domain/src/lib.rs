pub mod adoption;
pub mod catalog;
pub mod config;
pub mod engine;
pub mod lockfile;
pub mod manifest;
pub mod materialize;
pub mod overrides;
pub mod render;
pub mod scope;

pub(crate) mod domain;

pub mod labels;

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

impl From<labels::Error> for Error {
    fn from(err: labels::Error) -> Self {
        match err {
            labels::Error::LabelManifest { reason } => Self::LabelManifest { reason },
            labels::Error::LabelLocal { reason } => Self::LabelLocal { reason },
            labels::Error::LabelList { repo, reason } => Self::LabelList { repo, reason },
            labels::Error::LabelOperationsFailed { count } => Self::LabelOperationsFailed { count },
            labels::Error::Io(e) => Self::Io(e),
        }
    }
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

/// Context passed through command execution.
pub struct RunContext<'a> {
    pub stdout: &'a mut dyn std::io::Write,
    pub stderr: &'a mut dyn std::io::Write,
    pub format: cli_core::OutputFormat,
    pub verbose: bool,
}

impl<'a> RunContext<'a> {
    pub fn json(&self) -> bool {
        self.format == cli_core::OutputFormat::Json
    }
    pub fn raw(&self) -> bool {
        self.format == cli_core::OutputFormat::Raw
    }
    pub fn human(&self) -> bool {
        self.format == cli_core::OutputFormat::Human
    }
}

pub use scope::{DEFAULT_REPO, RefArgs, ScopeArgs};
