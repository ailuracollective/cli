use std::io::{self, Write};

use ailura_core::{Command, CommandContext, CommandMetadata, CommandResult, RenderOutput};
use serde::Serialize;

use crate::application::sources::{
    DownloadOutput, LocalVersionsOutput, RemoteVersionsOutput, VersionSources,
};
use crate::commands::inputs::source::SourceArgs;

pub struct VersionsCommand<S: VersionSources + Send + Sync>(pub S);

#[derive(Debug, clap::Args)]
pub struct VersionsInput {
    #[command(flatten)]
    pub source: SourceArgs,

    /// List the versions published on the remote instead of the local ones.
    #[arg(long, conflicts_with = "download")]
    pub remote: bool,

    /// Download a version: the number shown by `--remote`, or a tag.
    #[arg(long, value_name = "VERSION")]
    pub download: Option<String>,

    /// Re-resolve a stored reference instead of reusing it.
    #[arg(long, requires = "download")]
    pub refresh: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum VersionsOutput {
    Local(LocalVersionsOutput),
    Remote(RemoteVersionsOutput),
    Download(DownloadOutput),
}

impl RenderOutput for VersionsOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        match self {
            VersionsOutput::Local(out) => {
                if out.versions.is_empty() {
                    writeln!(
                        stdout,
                        "no versions stored yet; run 'standards versions --remote' to see what is available"
                    )?;
                    return Ok(());
                }
                writeln!(stdout, "local versions in {}", out.root)?;
                for v in &out.versions {
                    if let Some(commit) = &v.commit {
                        writeln!(stdout, "  {} ({commit})", v.version)?;
                    } else {
                        writeln!(stdout, "  {}", v.version)?;
                    }
                }
                Ok(())
            }
            VersionsOutput::Remote(out) => {
                if out.versions.is_empty() {
                    writeln!(stdout, "{} publishes no versions", out.repository)?;
                    return Ok(());
                }
                writeln!(stdout, "available versions for {}", out.repository)?;
                for v in &out.versions {
                    let stored = if v.downloaded { " (downloaded)" } else { "" };
                    writeln!(stdout, "  {}. {}{stored}", v.number, v.version)?;
                }
                Ok(())
            }
            VersionsOutput::Download(out) => {
                if out.downloaded {
                    writeln!(
                        stdout,
                        "downloaded {} into {} (commit: {})",
                        out.version, out.path, out.commit
                    )?;
                } else {
                    writeln!(
                        stdout,
                        "{} is already stored in {} (commit: {})",
                        out.version, out.path, out.commit
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl<S: VersionSources + Send + Sync> Command for VersionsCommand<S> {
    type Input = VersionsInput;
    type Output = VersionsOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("versions", "List local or remote versions of the standard.")
            .with_aliases(&["v"])
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        let repo = input.source.repo();
        if let Some(selector) = input.download {
            let out = self
                .0
                .download(repo, &selector, input.refresh)
                .map_err(|e| e.to_command_error())?;
            return Ok(VersionsOutput::Download(out));
        }
        if input.remote {
            let out = self.0.list_remote(repo).map_err(|e| e.to_command_error())?;
            return Ok(VersionsOutput::Remote(out));
        }
        let out = self.0.list_local(repo).map_err(|e| e.to_command_error())?;
        Ok(VersionsOutput::Local(out))
    }
}
