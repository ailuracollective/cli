use std::io::{self, Write};
use std::sync::Arc;

use crate::application::inspection;
use crate::application::ports::SourcesGateway;
use crate::application::sources::{self, CachePolicy};
use crate::commands::inputs::scope::ScopeArgs;

#[derive(Debug, clap::Args)]
pub struct ShowInput {
    #[command(flatten)]
    pub scope: ScopeArgs,
    /// Path inside the repository, for example `.github/labels.yml`.
    pub path: String,
}

pub struct Show {
    pub gateway: Arc<dyn SourcesGateway>,
}

impl cli_core::output::RenderOutput for inspection::ShowOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        if let Some(entries) = &self.entries {
            writeln!(
                stdout,
                "{}@{}:{}",
                self.repository, self.revision, self.path
            )?;
            for entry in entries {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path)?;
                } else {
                    let p = entry.path.trim_end_matches('/');
                    writeln!(stdout, "{}  {} B", p, entry.size.unwrap_or(0))?;
                }
            }
            return Ok(());
        }
        if let Some(content) = &self.content {
            write!(stdout, "{content}")?;
            if !content.ends_with('\n') {
                writeln!(stdout)?;
            }
        }
        Ok(())
    }

    fn render_raw(&self, stdout: &mut dyn Write) -> cli_core::CommandResult<()> {
        if let Some(entries) = &self.entries {
            writeln!(
                stdout,
                "{}@{}:{}",
                self.repository, self.revision, self.path
            )
            .map_err(cli_core::CommandError::from)?;
            for entry in entries {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path).map_err(cli_core::CommandError::from)?;
                } else {
                    let p = entry.path.trim_end_matches('/');
                    writeln!(stdout, "{}  {} B", p, entry.size.unwrap_or(0))
                        .map_err(cli_core::CommandError::from)?;
                }
            }
            return Ok(());
        }
        if let Some(bytes) = &self.raw_bytes {
            stdout
                .write_all(bytes)
                .map_err(cli_core::CommandError::from)?;
            if !bytes.ends_with(b"\n") {
                stdout
                    .write_all(b"\n")
                    .map_err(cli_core::CommandError::from)?;
            }
            return Ok(());
        }
        if let Some(content) = &self.content {
            stdout
                .write_all(content.as_bytes())
                .map_err(cli_core::CommandError::from)?;
            if !content.ends_with('\n') {
                stdout
                    .write_all(b"\n")
                    .map_err(cli_core::CommandError::from)?;
            }
        }
        Ok(())
    }
}

impl cli_core::Command for Show {
    type Input = ShowInput;
    type Output = inspection::ShowOutput;

    fn metadata() -> cli_core::CommandMetadata {
        cli_core::CommandMetadata::new(
            "show",
            "Print one artifact from the remote. A directory lists its entries.",
        )
        .with_aliases(&["sh"])
    }

    fn supported_formats() -> &'static [cli_core::OutputFormat] {
        &[
            cli_core::OutputFormat::Human,
            cli_core::OutputFormat::Json,
            cli_core::OutputFormat::Raw,
        ]
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut cli_core::CommandContext<'_>,
    ) -> cli_core::CommandResult<Self::Output> {
        let provider = self
            .gateway
            .source_provider(input.scope.repo())
            .map_err(map_err)?;
        let store = self.gateway.cache_store().map_err(map_err)?;
        let source = input.scope.source();
        let resolved = sources::resolve_with_ports(
            input.scope.repo(),
            &source,
            provider.as_ref(),
            store.as_ref(),
            CachePolicy::ReadWrite,
        )
        .map_err(map_err)?;
        inspection::build_show(
            self.gateway.snapshot_reader(&resolved.snapshot).as_ref(),
            &input.path,
        )
        .map_err(map_err)
    }
}

fn map_err(err: crate::application::ports::SourceError) -> cli_core::CommandError {
    crate::Error::from(err).to_command_error()
}
