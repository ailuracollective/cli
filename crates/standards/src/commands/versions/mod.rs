use serde::Serialize;

use crate::Error;
use crate::application::ports::SourceProvider;
use crate::application::sources::{CachePolicy, SourceKind};
use crate::cli::{ScopeArgs, VersionsIntent};
use crate::infrastructure::cache::{RepositoryStore, Store};

#[derive(Debug, Clone, Serialize)]
pub struct LocalVersionsOutput {
    pub repository: String,
    pub root: String,
    pub versions: Vec<LocalVersion>,
}

impl cli_core::output::RenderOutput for LocalVersionsOutput {
    fn render_human(&self, stdout: &mut dyn std::io::Write) -> std::io::Result<()> {
        if self.versions.is_empty() {
            writeln!(
                stdout,
                "no versions stored yet; run 'standards versions --remote' to see what is available"
            )?;
            return Ok(());
        }
        writeln!(stdout, "local versions in {}", self.root)?;
        for v in &self.versions {
            if let Some(commit) = &v.commit {
                writeln!(stdout, "  {} ({commit})", v.version)?;
            } else {
                writeln!(stdout, "  {}", v.version)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalVersion {
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteVersionsOutput {
    pub repository: String,
    pub versions: Vec<RemoteVersion>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteVersion {
    pub number: usize,
    pub version: String,
    pub downloaded: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadOutput {
    pub version: String,
    pub path: String,
    pub commit: String,
    pub downloaded: bool,
}

impl cli_core::output::RenderOutput for RemoteVersionsOutput {
    fn render_human(&self, stdout: &mut dyn std::io::Write) -> std::io::Result<()> {
        if self.versions.is_empty() {
            writeln!(stdout, "{} publishes no versions", self.repository)?;
            return Ok(());
        }
        writeln!(stdout, "available versions for {}", self.repository)?;
        for v in &self.versions {
            let stored = if v.downloaded { " (downloaded)" } else { "" };
            writeln!(stdout, "  {}. {}{stored}", v.number, v.version)?;
        }
        Ok(())
    }
}

impl cli_core::output::RenderOutput for DownloadOutput {
    fn render_human(&self, stdout: &mut dyn std::io::Write) -> std::io::Result<()> {
        if self.downloaded {
            writeln!(
                stdout,
                "downloaded {} into {} (commit: {})",
                self.version, self.path, self.commit
            )?;
        } else {
            writeln!(
                stdout,
                "{} is already stored in {} (commit: {})",
                self.version, self.path, self.commit
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum VersionsOutput {
    Local(LocalVersionsOutput),
    Remote(RemoteVersionsOutput),
    Download(DownloadOutput),
}

impl cli_core::output::RenderOutput for VersionsOutput {
    fn render_human(&self, stdout: &mut dyn std::io::Write) -> std::io::Result<()> {
        match self {
            Self::Local(v) => v.render_human(stdout),
            Self::Remote(v) => v.render_human(stdout),
            Self::Download(v) => v.render_human(stdout),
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

impl VersionsInput {
    fn intent(&self) -> VersionsIntent {
        match (&self.download, self.remote) {
            (Some(version), _) => VersionsIntent::Download(version.clone()),
            (None, true) => VersionsIntent::Remote,
            (None, false) => VersionsIntent::Local,
        }
    }
}

pub struct Versions;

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
        run_scoped(&input.scope, input.intent(), input.refresh).map_err(|e| e.to_command_error())
    }
}

fn run_scoped(
    scope: &ScopeArgs,
    intent: VersionsIntent,
    refresh: bool,
) -> Result<VersionsOutput, Error> {
    match intent {
        VersionsIntent::Local => local_output(&Store::open()?, scope.repo()),
        VersionsIntent::Remote => {
            let (transport, store) = crate::commands::shared::runtime::compose(scope.repo())?;
            remote_output(&transport, scope.repo(), &store)
        }
        VersionsIntent::Download(selector) => {
            let (transport, store) = crate::commands::shared::runtime::compose(scope.repo())?;
            download_output(
                &transport,
                &store.for_repository(scope.repo())?,
                &selector,
                refresh,
            )
        }
    }
}

fn local_output(store: &Store, repo: &str) -> Result<VersionsOutput, Error> {
    let repo_store = store
        .for_repository(repo)
        .map_err(crate::commands::shared::runtime::map_cache_error)?;
    let versions = repo_store
        .installed()
        .map_err(crate::commands::shared::runtime::map_cache_error)?;
    let mut items = Vec::new();
    for version in &versions {
        let commit = repo_store
            .cached_with_commit(version)
            .map_err(crate::commands::shared::runtime::map_cache_error)?
            .map(|(_, c)| c)
            .filter(|c| !c.is_empty());
        items.push(LocalVersion {
            version: version.clone(),
            commit,
        });
    }
    Ok(VersionsOutput::Local(LocalVersionsOutput {
        repository: repo.to_string(),
        root: store.root().display().to_string(),
        versions: items,
    }))
}

fn remote_output(
    transport: &dyn SourceProvider,
    repo: &str,
    store: &Store,
) -> Result<VersionsOutput, Error> {
    let repo_store = store
        .for_repository(repo)
        .map_err(crate::commands::shared::runtime::map_cache_error)?;
    let versions = transport
        .versions()
        .map_err(crate::commands::shared::runtime::map_source_error)?;
    let mut items = Vec::new();
    for (index, version) in versions.iter().enumerate() {
        let downloaded = repo_store
            .cached(version)
            .map_err(crate::commands::shared::runtime::map_cache_error)?
            .is_some();
        items.push(RemoteVersion {
            number: index + 1,
            version: version.clone(),
            downloaded,
        });
    }
    Ok(VersionsOutput::Remote(RemoteVersionsOutput {
        repository: repo.to_string(),
        versions: items,
    }))
}

fn download_output(
    transport: &dyn SourceProvider,
    store: &RepositoryStore,
    requested: &str,
    refresh: bool,
) -> Result<VersionsOutput, Error> {
    let reference = match requested.parse::<usize>() {
        Ok(number) => {
            let versions = transport
                .versions()
                .map_err(crate::commands::shared::runtime::map_source_error)?;
            if number == 0 || number > versions.len() {
                return Err(Error::NoVersionNumber {
                    requested: number,
                    available: versions.len(),
                });
            }
            versions[number - 1].clone()
        }
        Err(_) => requested.to_string(),
    };
    // use read-only or read-write depending on dry-run? versions download is not dry-run command; use ReadWrite.
    // honor refresh by resolving through mutable source when refresh requested.
    let source = SourceKind::Rev(reference.clone());
    let cache = CachePolicy::ReadWrite;
    // If not refresh and cached, reuse.
    if !refresh {
        if let Some((path, commit)) = store
            .cached_with_commit(&reference)
            .map_err(crate::commands::shared::runtime::map_cache_error)?
        {
            return Ok(VersionsOutput::Download(DownloadOutput {
                version: reference,
                path: path.display().to_string(),
                commit,
                downloaded: false,
            }));
        }
    }
    // resolve commit and fetch
    let commit = transport
        .resolve_commit(&reference)
        .map_err(crate::commands::shared::runtime::map_source_error)?
        .to_ascii_lowercase();
    let downloaded;
    let path = if let Some(path) = store
        .object(&commit)
        .map_err(crate::commands::shared::runtime::map_cache_error)?
    {
        downloaded = false;
        path
    } else {
        let tarball = transport
            .fetch(&commit)
            .map_err(crate::commands::shared::runtime::map_source_error)?;
        let path = store
            .publish(&commit, &tarball)
            .map_err(crate::commands::shared::runtime::map_cache_error)?;
        downloaded = true;
        path
    };
    store
        .remember(&reference, &commit)
        .map_err(crate::commands::shared::runtime::map_cache_error)?;
    let _ = (source, cache);
    Ok(VersionsOutput::Download(DownloadOutput {
        version: reference,
        path: path.display().to_string(),
        commit,
        downloaded,
    }))
}
