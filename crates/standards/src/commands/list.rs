use std::io::{self, Write};
use std::sync::Arc;

use crate::application::inspection;
use crate::application::ports::SourcesGateway;
use crate::application::sources::{self, CachePolicy};
use crate::commands::inputs::scope::ScopeArgs;

#[derive(Debug, clap::Args)]
pub struct ListInput {
    #[command(flatten)]
    pub scope: ScopeArgs,
}

pub struct List {
    pub gateway: Arc<dyn SourcesGateway>,
}

impl cli_core::output::RenderOutput for inspection::ListOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        let origin = format!("{}@{}", self.repository, self.revision);
        for root in &self.roots {
            writeln!(stdout, "{origin}:{}", root.path)?;
            for entry in &root.artifacts {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path)?;
                } else {
                    let p = entry.path.trim_end_matches('/');
                    writeln!(stdout, "{}  {} B", p, entry.size.unwrap_or(0))?;
                }
            }
        }
        Ok(())
    }
}

impl cli_core::Command for List {
    type Input = ListInput;
    type Output = inspection::ListOutput;

    fn metadata() -> cli_core::CommandMetadata {
        cli_core::CommandMetadata::new(
            "list",
            "List the artifacts of the standard as they exist in that version.",
        )
        .with_aliases(&["ls"])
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
        inspection::build_list(self.gateway.snapshot_reader(&resolved.snapshot).as_ref())
            .map_err(map_err)
    }
}

fn map_err(err: crate::application::ports::SourceError) -> cli_core::CommandError {
    crate::Error::from(err).to_command_error()
}
