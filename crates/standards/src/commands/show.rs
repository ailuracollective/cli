use std::io::{self, Write};

use ailura_core::{
    Command, CommandContext, CommandMetadata, CommandResult, OutputFormat, RenderOutput,
};
use serde::Serialize;

use crate::application::inspection::{self, ShowOutput, SnapshotSource};
use crate::commands::inputs::source::SourceArgs;

pub struct ShowCommand<S: SnapshotSource + Send + Sync>(pub S);

#[derive(Debug, clap::Args)]
pub struct ShowInput {
    #[command(flatten)]
    pub source: SourceArgs,

    /// Path inside the repository, for example `.github/labels.yml`.
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShowCommandOutput {
    #[serde(flatten)]
    pub data: ShowOutput,
    /// Raw bytes preserved for raw output mode.
    #[serde(skip)]
    pub raw_bytes: Option<Vec<u8>>,
}

impl RenderOutput for ShowCommandOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        if let Some(entries) = &self.data.entries {
            let origin = format!("{}@{}", self.data.repository, self.data.revision);
            writeln!(stdout, "{origin}:{}", self.data.path)?;
            for entry in entries {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path)?;
                } else {
                    writeln!(stdout, "{}  {} B", entry.path, entry.size.unwrap_or(0))?;
                }
            }
            return Ok(());
        }
        if let Some(content) = &self.data.content {
            write!(stdout, "{content}")?;
            if !content.ends_with('\n') {
                writeln!(stdout)?;
            }
        }
        Ok(())
    }

    fn render_raw(&self, stdout: &mut dyn Write) -> ailura_core::CommandResult<()> {
        if let Some(bytes) = &self.raw_bytes {
            stdout
                .write_all(bytes)
                .map_err(ailura_core::CommandError::from)?;
            if !bytes.ends_with(b"\n") {
                stdout
                    .write_all(b"\n")
                    .map_err(ailura_core::CommandError::from)?;
            }
            return Ok(());
        }
        // directory: fall back to human-like listing
        if let Some(entries) = &self.data.entries {
            let origin = format!("{}@{}", self.data.repository, self.data.revision);
            writeln!(stdout, "{origin}:{}", self.data.path)
                .map_err(ailura_core::CommandError::from)?;
            for entry in entries {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path).map_err(ailura_core::CommandError::from)?;
                } else {
                    writeln!(stdout, "{}  {} B", entry.path, entry.size.unwrap_or(0))
                        .map_err(ailura_core::CommandError::from)?;
                }
            }
            return Ok(());
        }
        Ok(())
    }
}

impl<S: SnapshotSource + Send + Sync> Command for ShowCommand<S> {
    type Input = ShowInput;
    type Output = ShowCommandOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("show", "Show one artifact from the standard.").with_aliases(&["sh"])
    }

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json, OutputFormat::Raw]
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
        let data = inspection::show(&snapshot, &input.path).map_err(|e| e.to_command_error())?;
        let raw_bytes = if data.kind == "file" {
            Some(
                snapshot
                    .read_bytes(&input.path)
                    .map_err(|e| e.to_command_error())?,
            )
        } else {
            None
        };
        Ok(ShowCommandOutput { data, raw_bytes })
    }
}
