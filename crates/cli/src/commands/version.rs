use std::io::{self, Write};

use serde::Serialize;

use cli_core::command::{Command, CommandContext, CommandMetadata, CommandResult};
use cli_core::output::RenderOutput;

/// `ailura version` (`v`): compiled CLI identity.
pub struct Version {
    pub name: &'static str,
    pub version: &'static str,
}

#[derive(Debug, clap::Args)]
pub struct VersionInput;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VersionOutput {
    pub name: String,
    pub version: String,
}

impl RenderOutput for VersionOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "{} {}", self.name, self.version)
    }
}

impl Command for Version {
    type Input = VersionInput;
    type Output = VersionOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("version", "Print version information.").with_aliases(&["v"])
    }

    fn execute(
        &self,
        _input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(VersionOutput {
            name: self.name.to_string(),
            version: self.version.to_string(),
        })
    }
}
