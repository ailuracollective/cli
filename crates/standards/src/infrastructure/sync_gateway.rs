use crate::Error;
use crate::application::labels::{DeleteReport, Label, SyncReport};
use crate::application::synchronization::{SyncRemotePort, SyncWorkspacePort};
pub struct FsSyncWorkspace;
impl SyncWorkspacePort for FsSyncWorkspace {
    fn load_labels(&self, path: &std::path::Path) -> Result<Vec<Label>, Error> {
        let yaml = std::fs::read_to_string(path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                Error::LabelManifest {
                    reason: format!(
                        "{} not found; run `standards init` or `standards update` first",
                        path.display()
                    ),
                }
            } else {
                Error::Io(err)
            }
        })?;
        Ok(super::documents::labels::parse_manifest(&yaml)?)
    }
    fn current_target_repo(&self) -> Option<String> {
        super::git::repository::current_origin_github_repo()
    }
}

pub struct GhSyncRemote;
impl SyncRemotePort for GhSyncRemote {
    fn list(&self, repo: &str) -> Result<Vec<String>, Error> {
        crate::infrastructure::github::labels::list_remote_labels(repo).map_err(Into::into)
    }
    fn sync(&self, repo: &str, labels: &[Label], remote: &[String]) -> SyncReport {
        crate::infrastructure::github::labels::sync(repo, labels, remote)
    }
    fn delete_planned(&self, repo: &str, planned: &[String]) -> DeleteReport {
        crate::infrastructure::github::labels::delete_planned(repo, planned)
    }
}
