use std::fmt;
use std::io;

/// Stable, typed command error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    code: String,
    message: String,
    exit_code: u8,
    presentation: Option<Box<ErrorPresentation>>,
}

impl CommandError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, exit_code: u8) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            exit_code: exit_code.max(1),
            presentation: None,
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

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message_text(&self) -> &str {
        &self.message
    }

    pub fn exit_code(&self) -> u8 {
        self.exit_code
    }

    /// Attach a structured result and terminal diagnostics for the runtime to render.
    pub fn with_details(mut self, document: serde_json::Value, diagnostics: Vec<String>) -> Self {
        self.presentation = Some(Box::new(ErrorPresentation {
            document,
            diagnostics,
        }));
        self
    }

    pub fn details(&self) -> Option<&serde_json::Value> {
        self.presentation.as_ref().map(|p| &p.document)
    }

    pub(crate) fn diagnostics(&self) -> Option<&[String]> {
        self.presentation.as_ref().map(|p| p.diagnostics.as_slice())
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorPresentation {
    document: serde_json::Value,
    diagnostics: Vec<String>,
}
