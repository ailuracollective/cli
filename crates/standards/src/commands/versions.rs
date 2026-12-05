use std::io;
use std::sync::Arc;

use serde::Serialize;

use crate::application::ports::SourcesGateway;
use crate::application::sources;
use crate::commands::inputs::scope::ScopeArgs;

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum VersionsOutput {
    Local(sources::LocalVersions),
    Remote(sources::RemoteVersions),
    Download(sources::DownloadedVersion),
}

impl cli_core::output::RenderOutput for VersionsOutput {
    fn render_human(&self, stdout: &mut dyn io::Write) -> io::Result<()> {
        match self {
            Self::Local(v) => {
                if v.versions.is_empty() {
                    writeln!(
                        stdout,
                        "no versions stored yet; run 'standards versions --remote' to see what is available"
                    )?;
                    return Ok(());
                }
                writeln!(stdout, "local versions in {}", v.root)?;
                for item in &v.versions {
                    if let Some(commit) = &item.commit {
                        writeln!(stdout, "  {} ({commit})", item.version)?;
                    } else {
                        writeln!(stdout, "  {}", item.version)?;
                    }
                }
                Ok(())
            }
            Self::Remote(v) => {
                if v.versions.is_empty() {
                    writeln!(stdout, "{} publishes no versions", v.repository)?;
                    return Ok(());
                }
                writeln!(stdout, "available versions for {}", v.repository)?;
                for item in &v.versions {
                    let stored = if item.downloaded { " (downloaded)" } else { "" };
                    writeln!(stdout, "  {}. {}{stored}", item.number, item.version)?;
                }
                Ok(())
            }
            Self::Download(v) => {
                if v.downloaded {
                    writeln!(
                        stdout,
                        "downloaded {} into {} (commit: {})",
                        v.version, v.path, v.commit
                    )?;
                } else {
                    writeln!(
                        stdout,
                        "{} is already stored in {} (commit: {})",
                        v.version, v.path, v.commit
                    )?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, clap::Args)]
pub struct VersionsInput {
    #[command(flatten)]
    pub scope: ScopeArgs,
    /// List the versions published on the remote instead of the local ones.
    #[arg(long, conflicts_with = "download")]
    pub remote: bool,
    /// Download a version: the number shown by `--remote`, or a tag.
    #[arg(long, value_name = "VERSION")]
    pub download: Option<String>,
    /// Re-resolve a stored reference instead of reusing it.
    ///
    /// A tag is immutable by convention, not by Git: one that was deleted and
    /// recreated still points, locally, to the commit this store already has.
    /// Use this after re-cutting a release.
    #[arg(long, requires = "download")]
    pub refresh: bool,
}

pub struct Versions {
    pub gateway: Arc<dyn SourcesGateway>,
}

impl cli_core::Command for Versions {
    type Input = VersionsInput;
    type Output = VersionsOutput;

    fn metadata() -> cli_core::CommandMetadata {
        cli_core::CommandMetadata::new(
            "versions",
            "List this repository's local or remote versions.",
        )
        .with_aliases(&["v"])
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut cli_core::CommandContext<'_>,
    ) -> cli_core::CommandResult<Self::Output> {
        let repo = input.scope.repo();
        let store = self.gateway.cache_store().map_err(map_err)?;
        if let Some(selector) = input.download {
            let provider = self.gateway.source_provider(repo).map_err(map_err)?;
            let out = sources::download_version(
                provider.as_ref(),
                store.as_ref(),
                repo,
                &selector,
                input.refresh,
            )
            .map_err(map_err)?;
            return Ok(VersionsOutput::Download(out));
        }
        if input.remote {
            let provider = self.gateway.source_provider(repo).map_err(map_err)?;
            let out = sources::list_remote_versions(provider.as_ref(), store.as_ref(), repo)
                .map_err(map_err)?;
            return Ok(VersionsOutput::Remote(out));
        }
        let out = sources::list_local_versions(store.as_ref(), repo).map_err(map_err)?;
        Ok(VersionsOutput::Local(out))
    }
}

fn map_err(err: crate::application::ports::SourceError) -> cli_core::CommandError {
    crate::Error::from(err).to_command_error()
}
