use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::cli::{ScopeArgs, VersionsIntent};
use ailura_versioning::provision::{Provisioned, Transport, ensure};
use ailura_versioning::store::{RepositoryStore, Store};

#[derive(Debug, Clone, Serialize)]
pub struct LocalVersionsOutput {
    pub repository: String,
    pub root: String,
    pub versions: Vec<LocalVersion>,
}

impl ailura_core::output::RenderOutput for LocalVersionsOutput {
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

impl ailura_core::output::RenderOutput for RemoteVersionsOutput {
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

impl ailura_core::output::RenderOutput for DownloadOutput {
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

impl ailura_core::output::RenderOutput for VersionsOutput {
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

impl ailura_core::Command for Versions {
    type Input = VersionsInput;
    type Output = VersionsOutput;

    fn metadata() -> ailura_core::CommandMetadata {
        ailura_core::CommandMetadata::new(
            "versions",
            "List this repository's local or remote versions.",
        )
        .with_aliases(&["v"])
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut ailura_core::CommandContext<'_>,
    ) -> ailura_core::CommandResult<Self::Output> {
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
    let repo_store = store.for_repository(repo)?;
    let versions = repo_store.installed()?;
    let mut items = Vec::new();
    for version in &versions {
        let commit = repo_store
            .cached_with_commit(version)?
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
    transport: &dyn Transport,
    repo: &str,
    store: &Store,
) -> Result<VersionsOutput, Error> {
    let repo_store = store.for_repository(repo)?;
    let versions = transport.versions()?;
    let mut items = Vec::new();
    for (index, version) in versions.iter().enumerate() {
        let downloaded = repo_store.cached(version)?.is_some();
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
    transport: &dyn Transport,
    store: &RepositoryStore,
    requested: &str,
    refresh: bool,
) -> Result<VersionsOutput, Error> {
    let reference = match requested.parse::<usize>() {
        Ok(number) => {
            let versions = transport.versions()?;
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
    let (path, commit, downloaded) = match ensure(transport, store, &reference, refresh)? {
        Provisioned::Reused {
            path: directory,
            commit,
        } => (directory, commit, false),
        Provisioned::Downloaded {
            path: directory,
            commit,
        } => (directory, commit, true),
    };
    Ok(VersionsOutput::Download(DownloadOutput {
        version: reference,
        path: path.display().to_string(),
        commit,
        downloaded,
    }))
}

/// `standards versions`: what is stored locally. Works without network access.
pub fn local(store: &Store, repo: &str, ctx: &mut RunContext<'_>) -> Result<(), Error> {
    let repo_store = store.for_repository(repo)?;
    let versions = repo_store.installed()?;

    let mut items = Vec::new();
    for version in &versions {
        let commit = repo_store
            .cached_with_commit(version)?
            .map(|(_, c)| c)
            .filter(|c| !c.is_empty());
        items.push(LocalVersion {
            version: version.clone(),
            commit,
        });
    }
    let out = LocalVersionsOutput {
        repository: repo.to_string(),
        root: store.root().display().to_string(),
        versions: items,
    };

    if ctx.format == ailura_core::OutputFormat::Json {
        ailura_core::output::write_json_line(ctx.stdout, &out)
            .map_err(|e| Error::Remote(e.to_string()))?;
        return Ok(());
    }

    if out.versions.is_empty() {
        writeln!(
            ctx.stdout,
            "no versions stored yet; run 'standards versions --remote' to see what is available"
        )?;
        return Ok(());
    }
    writeln!(ctx.stdout, "local versions in {}", out.root)?;
    for v in &out.versions {
        if let Some(commit) = &v.commit {
            writeln!(ctx.stdout, "  {} ({commit})", v.version)?;
        } else {
            writeln!(ctx.stdout, "  {}", v.version)?;
        }
    }
    Ok(())
}

/// `standards versions --remote`: what the remote publishes, numbered for
/// `--download`.
pub fn remote(
    transport: &dyn Transport,
    repo: &str,
    store: &Store,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let repo_store = store.for_repository(repo)?;
    let versions = transport.versions()?;

    let mut items = Vec::new();
    for (index, version) in versions.iter().enumerate() {
        let downloaded = repo_store.cached(version)?.is_some();
        items.push(RemoteVersion {
            number: index + 1,
            version: version.clone(),
            downloaded,
        });
    }
    let out = RemoteVersionsOutput {
        repository: repo.to_string(),
        versions: items,
    };

    if ctx.format == ailura_core::OutputFormat::Json {
        ailura_core::output::write_json_line(ctx.stdout, &out)
            .map_err(|e| Error::Remote(e.to_string()))?;
        return Ok(());
    }

    if out.versions.is_empty() {
        writeln!(ctx.stdout, "{repo} publishes no versions")?;
        return Ok(());
    }
    writeln!(ctx.stdout, "available versions for {repo}")?;
    for v in &out.versions {
        let stored = if v.downloaded { " (downloaded)" } else { "" };
        writeln!(ctx.stdout, "  {}. {}{stored}", v.number, v.version)?;
    }
    Ok(())
}

/// `standards versions --download=<number|tag>`.
#[cfg(test)]
pub(crate) fn download(
    transport: &dyn Transport,
    store: &RepositoryStore,
    requested: &str,
    refresh: bool,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let reference = match requested.parse::<usize>() {
        Ok(number) => {
            let versions = transport.versions()?;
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

    let (path, commit, downloaded) = match ensure(transport, store, &reference, refresh)? {
        Provisioned::Reused {
            path: directory,
            commit,
        } => (directory, commit, false),
        Provisioned::Downloaded {
            path: directory,
            commit,
        } => (directory, commit, true),
    };
    let out = DownloadOutput {
        version: reference.clone(),
        path: path.display().to_string(),
        commit,
        downloaded,
    };

    if ctx.format == ailura_core::OutputFormat::Json {
        ailura_core::output::write_json_line(ctx.stdout, &out)
            .map_err(|e| Error::Remote(e.to_string()))?;
        return Ok(());
    }
    if out.downloaded {
        writeln!(
            ctx.stdout,
            "downloaded {} into {} (commit: {})",
            out.version, out.path, out.commit
        )?;
    } else {
        writeln!(
            ctx.stdout,
            "{} is already stored in {} (commit: {})",
            out.version, out.path, out.commit
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::{download, local, remote};
    use crate::RunContext;
    use crate::Store;
    use crate::test_support::{TempDir, tarball};
    use ailura_versioning::provision::Transport;

    const REPO: &str = "acme/std";
    const COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    struct FakeTransport {
        versions: Vec<String>,
        fetches: RefCell<Vec<String>>,
    }

    struct MovingTransport {
        resolved: RefCell<usize>,
        fetched: RefCell<Vec<String>>,
    }

    impl Transport for MovingTransport {
        fn latest_release(&self) -> Result<String, ailura_versioning::Error> {
            Ok("v1.0.0".into())
        }
        fn versions(&self) -> Result<Vec<String>, ailura_versioning::Error> {
            Ok(vec!["v1.0.0".into()])
        }
        fn resolve_commit(&self, _reference: &str) -> Result<String, ailura_versioning::Error> {
            let mut calls = self.resolved.borrow_mut();
            *calls += 1;
            Ok(if *calls == 1 {
                "a".repeat(40)
            } else {
                "b".repeat(40)
            })
        }
        fn fetch(&self, reference: &str) -> Result<Vec<u8>, ailura_versioning::Error> {
            self.fetched.borrow_mut().push(reference.to_string());
            Ok(tarball(&[("root/.github/labels.yml", "x\n")]))
        }
    }

    impl FakeTransport {
        fn new(versions: &[&str]) -> Self {
            Self {
                versions: versions.iter().map(|v| v.to_string()).collect(),
                fetches: RefCell::new(Vec::new()),
            }
        }
    }

    impl Transport for FakeTransport {
        fn latest_release(&self) -> Result<String, ailura_versioning::Error> {
            Ok(self.versions.first().cloned().unwrap_or_default())
        }
        fn versions(&self) -> Result<Vec<String>, ailura_versioning::Error> {
            Ok(self.versions.clone())
        }
        fn resolve_commit(&self, reference: &str) -> Result<String, ailura_versioning::Error> {
            self.fetches.borrow_mut().push(reference.to_string());
            Ok(COMMIT.into())
        }
        fn fetch(&self, reference: &str) -> Result<Vec<u8>, ailura_versioning::Error> {
            assert_eq!(reference, COMMIT);
            Ok(tarball(&[("root/.github/labels.yml", "x\n")]))
        }
    }

    fn ctx<'a>(out: &'a mut Vec<u8>, err: &'a mut Vec<u8>) -> RunContext<'a> {
        RunContext {
            stdout: out,
            stderr: err,
            format: ailura_core::OutputFormat::Human,
            verbose: false,
        }
    }

    #[test]
    fn local_listing_is_empty_and_offline_safe() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        local(&store, REPO, &mut ctx(&mut stdout, &mut stderr)).expect("list");
        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains("no versions stored yet"), "{text}");
    }

    #[test]
    fn local_listing_shows_stored_versions_only() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let scoped = store.for_repository(REPO).unwrap();
        scoped.publish(COMMIT, &tarball(&[("r/a", "1")])).unwrap();
        scoped.remember("release/1.0", COMMIT).unwrap();
        scoped.remember("v0.5.0", COMMIT).unwrap();
        let other = store.for_repository("acme/other").unwrap();
        other.publish(COMMIT, &tarball(&[("r/a", "2")])).unwrap();
        other.remember("other", COMMIT).unwrap();

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        local(&store, "ACME/Std", &mut ctx(&mut stdout, &mut stderr)).expect("list");
        let text = String::from_utf8(stdout).unwrap();
        assert!(text.ends_with("  release/1.0 (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)\n  v0.5.0 (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)\n"), "{text}");
    }

    #[test]
    fn remote_listing_is_numbered_and_marks_downloaded_versions() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let scoped = store.for_repository(REPO).unwrap();
        scoped.publish(COMMIT, &tarball(&[("r/a", "2")])).unwrap();
        scoped.remember("v0.5.0", COMMIT).unwrap();
        let other = store.for_repository("acme/other").unwrap();
        other.publish(COMMIT, &tarball(&[("r/a", "1")])).unwrap();
        other.remember("v1.0.0", COMMIT).unwrap();
        let transport = FakeTransport::new(&["v1.0.0", "v0.5.0"]);

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        remote(
            &transport,
            "acme/std",
            &store,
            &mut ctx(&mut stdout, &mut stderr),
        )
        .expect("list");

        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains("  1. v1.0.0\n"), "{text}");
    }

    #[test]
    fn download_uses_cache_and_refresh_fetches_again() {
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"))
            .for_repository(REPO)
            .unwrap();
        let transport = MovingTransport {
            resolved: RefCell::new(0),
            fetched: RefCell::new(Vec::new()),
        };
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        download(
            &transport,
            &store,
            "v1.0.0",
            false,
            &mut ctx(&mut stdout, &mut stderr),
        )
        .expect("download");
        download(
            &transport,
            &store,
            "v1.0.0",
            false,
            &mut ctx(&mut stdout, &mut stderr),
        )
        .expect("reuse");
        assert_eq!(transport.fetched.borrow().len(), 1);

        download(
            &transport,
            &store,
            "v1.0.0",
            true,
            &mut ctx(&mut stdout, &mut stderr),
        )
        .expect("refresh");
        assert_eq!(transport.fetched.borrow().len(), 2);
    }
}
