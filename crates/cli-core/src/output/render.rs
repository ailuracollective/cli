use std::io::{self, Write};

use serde::Serialize;

use crate::error::{CommandError, CommandResult};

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

pub fn render_json<T: Serialize>(value: &T, stdout: &mut dyn Write) -> CommandResult<()> {
    write_json_line(stdout, value)
        .map_err(|e| CommandError::runtime("json_serialization", e.to_string()))
}

/// Centralized JSON document formatting: one JSON value + newline, no ANSI/extra text.
pub fn write_json_line<T: Serialize>(stdout: &mut dyn Write, value: &T) -> io::Result<()> {
    let json = serde_json::to_string(value).map_err(io::Error::other)?;
    writeln!(stdout, "{json}")
}
