use std::io::Write;

use crate::output::OutputFormat;

/// Clipboard service abstraction for injectable handoff behavior.
pub trait Clipboard {
    fn copy(&self, text: &str) -> Result<(), String>;
}

/// Injectable runtime services.
pub struct Services<'a> {
    pub prompter: Option<&'a dyn crate::interaction::Prompter>,
    pub clipboard: Option<&'a dyn Clipboard>,
    pub is_tty: bool,
}

impl<'a> Default for Services<'a> {
    fn default() -> Self {
        Self {
            prompter: None,
            clipboard: None,
            is_tty: crate::interaction::is_tty(),
        }
    }
}

/// Explicit services available to command execution.
pub struct CommandContext<'a> {
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
    pub format: OutputFormat,
    pub verbose: bool,
    pub services: Services<'a>,
}
