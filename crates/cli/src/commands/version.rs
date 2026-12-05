use std::io::{self, Write};

use ailura_core::{Command, CommandContext, CommandMetadata, CommandResult, RenderOutput};
use serde::Serialize;

/// `ailura version` (`v`): reports the application identity.
pub struct Version;

#[derive(Debug, clap::Args)]
pub struct VersionInput {}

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
        CommandMetadata::new("version", "Show the application version.").with_aliases(&["v"])
    }

    fn execute(
        &self,
        _input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(VersionOutput {
            name: "ailura".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }
}
