use std::fmt;
use std::io;

/// Stable, typed command error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    code: String,
    message: String,
    exit_code: u8,
    /// If true, the error was already written to stderr (transitional).
    reported: bool,
}

impl CommandError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, exit_code: u8) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            exit_code: exit_code.max(1),
            reported: false,
        }
    }

    pub fn invalid_usage(message: impl Into<String>) -> Self {
        Self::new("invalid_usage", message, 2)
    }

    pub fn runtime(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, message, 1)
    }

    pub fn message(message: impl Into<String>) -> Self {
        Self::runtime("error", message)
    }

    /// The command already reported its failure (legacy/transitional).
    pub fn reported() -> Self {
        Self {
            code: "error".to_string(),
            message: "command failed".to_string(),
            exit_code: 1,
            reported: true,
        }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message_text(&self) -> &str {
        &self.message
    }

    pub fn exit_code(&self) -> u8 {
        self.exit_code
    }

    pub fn is_reported(&self) -> bool {
        self.reported
    }

    pub fn with_reported(mut self) -> Self {
        self.reported = true;
        self
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<io::Error> for CommandError {
    fn from(err: io::Error) -> Self {
        Self::runtime("io_error", err.to_string())
    }
}

pub type CommandResult<T> = Result<T, CommandError>;
