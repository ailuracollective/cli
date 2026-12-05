use crate::application::ports::SourceError;
use crate::infrastructure::cache::CacheError;

pub(crate) fn map_source_error(err: SourceError) -> Error {
    match err {
        SourceError::Repo { value } => Error::Repo { value },
        SourceError::NoRelease { repo } => Error::NoRelease { repo },
        SourceError::NoSuchVersion { repo, reference } => Error::NoSuchVersion { repo, reference },
        SourceError::NoVersionNumber {
            requested,
            available,
        } => Error::NoVersionNumber {
            requested,
            available,
        },
        SourceError::Remote(msg) => Error::Remote(msg),
        SourceError::NotFound { path } => Error::NotFound { path },
        SourceError::NotText { path } => Error::NotText { path },
        SourceError::Io(e) => Error::Io(e),
        SourceError::Cache(e) => map_cache_error(e),
    }
}

pub(crate) fn map_cache_error(err: CacheError) -> Error {
    match err {
        CacheError::InvalidRepository { value } => Error::Repo { value },
        CacheError::InvalidReference { value } => {
            Error::Remote(format!("invalid reference '{value}'"))
        }
        CacheError::InvalidCommit { value } => {
            Error::Remote(format!("invalid commit id '{value}'"))
        }
        CacheError::Io(e) => Error::Io(e),
    }
}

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

impl From<crate::application::labels::Error> for Error {
    fn from(err: crate::application::labels::Error) -> Self {
        match err {
            crate::application::labels::Error::LabelManifest { reason } => {
                Self::LabelManifest { reason }
            }
            crate::application::labels::Error::LabelLocal { reason } => Self::LabelLocal { reason },
            crate::application::labels::Error::LabelList { repo, reason } => {
                Self::LabelList { repo, reason }
            }
            crate::application::labels::Error::LabelOperationsFailed { count } => {
                Self::LabelOperationsFailed { count }
            }
            crate::application::labels::Error::Io(e) => Self::Io(e),
        }
    }
}

impl From<crate::infrastructure::cache::CacheError> for Error {
    fn from(err: crate::infrastructure::cache::CacheError) -> Self {
        crate::error::map_cache_error(err)
    }
}

impl From<crate::application::ports::SourceError> for Error {
    fn from(err: crate::application::ports::SourceError) -> Self {
        crate::error::map_source_error(err)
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

    pub fn to_command_error(&self) -> cli_core::CommandError {
        cli_core::CommandError::new(self.code(), self.to_string(), self.exit_code())
    }
}
