use crate::application::ports::{CacheStore, SourceProvider, SourceResult, SourcesGateway};
use crate::infrastructure::cache::Store;
use crate::infrastructure::github::sources::{GitHubSource, ReqwestRunner};

/// Real gateway composing GitHub transport and local store.
#[derive(Debug, Default, Clone)]
pub struct DefaultGateway;

impl SourcesGateway for DefaultGateway {
    fn snapshot_reader(
        &self,
        handle: &crate::application::ports::SnapshotLocation,
    ) -> Box<dyn crate::application::ports::SnapshotReader> {
        Box::new(crate::infrastructure::cache::Snapshot::new(
            handle.origin(),
            handle.root().to_path_buf(),
        ))
    }

    fn source_provider(&self, repo: &str) -> SourceResult<Box<dyn SourceProvider>> {
        Ok(Box::new(GitHubSource::<ReqwestRunner>::new(repo)?))
    }

    fn cache_store(&self) -> SourceResult<Box<dyn CacheStore>> {
        Ok(Box::new(Store::open()?))
    }
}
