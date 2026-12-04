use std::fmt;
use std::io::{self, Write};
use std::str::FromStr;

use serde::Serialize;

use crate::command::{CommandError, CommandResult};

/// Output format selected by `-o/--output`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Human,
    Json,
    Raw,
}

impl OutputFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Json => "json",
            Self::Raw => "raw",
        }
    }

    pub const ALL: &'static [OutputFormat] =
        &[OutputFormat::Human, OutputFormat::Json, OutputFormat::Raw];
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for OutputFormat {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "human" => Ok(Self::Human),
            "json" => Ok(Self::Json),
            "raw" => Ok(Self::Raw),
            _ => Err(format!(
                "invalid output format '{s}': expected one of human, json, raw"
            )),
        }
    }
}

/// Typed output rendered by the runtime.
pub trait RenderOutput: Serialize {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()>;

    /// Raw rendering. Commands that do not support raw should not advertise it.
    fn render_raw(&self, _stdout: &mut dyn Write) -> CommandResult<()> {
        Err(CommandError::invalid_usage(
            "raw output is not supported by this command",
        ))
    }
}

/// JSON error schema emitted by the runtime.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

impl ErrorEnvelope {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            error: ErrorBody {
                code: code.into(),
                message: message.into(),
            },
        }
    }
}

pub fn render_json<T: Serialize>(value: &T, stdout: &mut dyn Write) -> CommandResult<()> {
    write_json_line(stdout, value)
        .map_err(|e| CommandError::runtime("json_serialization", e.to_string()))
}

/// Centralized JSON document formatting: one JSON value + newline, no ANSI/extra text.
pub fn write_json_line<T: Serialize>(stdout: &mut dyn Write, value: &T) -> io::Result<()> {
    let json = serde_json::to_string(value).map_err(io::Error::other)?;
    writeln!(stdout, "{json}")
}

pub fn render_error_json(err: &CommandError, stdout: &mut dyn Write) -> io::Result<()> {
    let envelope = ErrorEnvelope::new(err.code(), err.message_text());
    let json = serde_json::to_string(&envelope).map_err(|e| io::Error::other(e.to_string()))?;
    writeln!(stdout, "{json}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_envelope_schema_is_stable() {
        let env = ErrorEnvelope::new("invalid_usage", "bad flag");
        let json = serde_json::to_value(&env).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"error":{"code":"invalid_usage","message":"bad flag"}})
        );
    }
}
