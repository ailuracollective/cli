use crate::Error;
use crate::GitHub;
use crate::application::inspection::SnapshotSource;
use crate::application::sources::{
    self, DownloadOutput, LocalVersionsOutput, RemoteVersionsOutput, VersionSources,
};
use crate::version::resolve;
use crate::version::snapshot::Snapshot;
use crate::version::source::Source;
use crate::version::store::Store;

/// Live snapshot source using the real store and GitHub transport.
#[derive(Clone)]
pub struct LiveSnapshotSource;

impl SnapshotSource for LiveSnapshotSource {
    fn snapshot(&self, repo: &str, source: &Source) -> Result<Snapshot, Error> {
        let transport = GitHub::new(repo)?;
        let store = Store::open()?;
        let (snapshot, _) = resolve::snapshot(repo, source, &transport, &store)?;
        Ok(snapshot)
    }
}

/// Live version sources using the real store and GitHub transport.
#[derive(Clone)]
pub struct LiveVersionSources;

impl VersionSources for LiveVersionSources {
    fn list_local(&self, repo: &str) -> Result<LocalVersionsOutput, Error> {
        let store = Store::open()?;
        sources::list_local(&store, repo)
    }

    fn list_remote(&self, repo: &str) -> Result<RemoteVersionsOutput, Error> {
        let transport = GitHub::new(repo)?;
        let store = Store::open()?;
        sources::list_remote(&transport, repo, &store)
    }

    fn download(
        &self,
        repo: &str,
        requested: &str,
        refresh: bool,
    ) -> Result<DownloadOutput, Error> {
        let transport = GitHub::new(repo)?;
        let store = Store::open()?;
        let repo_store = store.for_repository(repo)?;
        sources::download(&transport, &repo_store, requested, refresh)
    }
}
