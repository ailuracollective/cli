use std::io::{self, Write};

use ailura_core::{Command, CommandContext, CommandMetadata, CommandResult, RenderOutput};
use serde::Serialize;

use crate::application::inspection::{self, ListOutput, SnapshotSource};
use crate::commands::inputs::source::SourceArgs;

pub struct ListCommand<S: SnapshotSource + Send + Sync>(pub S);

#[derive(Debug, clap::Args)]
pub struct ListInput {
    #[command(flatten)]
    pub source: SourceArgs,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListCommandOutput {
    #[serde(flatten)]
    pub data: ListOutput,
}

impl RenderOutput for ListCommandOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        let origin = format!("{}@{}", self.data.repository, self.data.revision);
        for section in &self.data.sections {
            writeln!(stdout, "{origin}:{}", section.source_path)?;
            for entry in &section.artifacts {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path)?;
                } else {
                    writeln!(stdout, "{}  {} B", entry.path, entry.size.unwrap_or(0))?;
                }
            }
        }
        Ok(())
    }
}

impl<S: SnapshotSource + Send + Sync> Command for ListCommand<S> {
    type Input = ListInput;
    type Output = ListCommandOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("list", "List the artifacts of the standard.").with_aliases(&["ls"])
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        let snapshot = self
            .0
            .snapshot(input.source.repo(), &input.source.source())
            .map_err(|e| e.to_command_error())?;
        let data = inspection::list(&snapshot).map_err(|e| e.to_command_error())?;
        Ok(ListCommandOutput { data })
    }
}
