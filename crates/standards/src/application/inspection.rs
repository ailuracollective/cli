use serde::Serialize;

use crate::Error;
use crate::version::snapshot::{Entry, Snapshot};
use crate::version::source::Source;

/// The standard lives at this path inside the repository.
pub const STANDARD_PATH: &str = ".github";
/// New declarative standards layout.
pub const AILURA_STANDARD_PATH: &str = ".ailura/standards";

/// Port for resolving a standard snapshot.
pub trait SnapshotSource {
    fn snapshot(&self, repo: &str, source: &Source) -> Result<Snapshot, Error>;
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Artifact {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListSection {
    pub source_path: String,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListOutput {
    pub repository: String,
    pub revision: String,
    pub sections: Vec<ListSection>,
}

impl ListOutput {
    pub fn artifacts(&self) -> impl Iterator<Item = &Artifact> {
        self.sections.iter().flat_map(|s| s.artifacts.iter())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ShowOutput {
    pub repository: String,
    pub revision: String,
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<Artifact>>,
}

/// Lists standard artifacts from a resolved snapshot.
pub fn list(snapshot: &Snapshot) -> Result<ListOutput, Error> {
    let (repository, revision) = split_origin(snapshot.origin());
    let mut sections = Vec::new();
    for path in [AILURA_STANDARD_PATH, STANDARD_PATH] {
        if snapshot.is_dir(path) {
            let entries = snapshot.list(path)?;
            sections.push(ListSection {
                source_path: path.to_string(),
                artifacts: entries.iter().map(artifact_from_entry).collect(),
            });
        }
    }
    if sections.is_empty() {
        return Err(Error::NotFound {
            path: AILURA_STANDARD_PATH.to_string(),
        });
    }
    Ok(ListOutput {
        repository,
        revision,
        sections,
    })
}

/// Shows one artifact or directory entries from a resolved snapshot.
pub fn show(snapshot: &Snapshot, path: &str) -> Result<ShowOutput, Error> {
    let (repository, revision) = split_origin(snapshot.origin());
    if snapshot.is_dir(path) {
        let entries = snapshot.list(path)?;
        return Ok(ShowOutput {
            repository,
            revision,
            path: path.to_string(),
            kind: "directory".to_string(),
            content: None,
            entries: Some(entries.iter().map(artifact_from_entry).collect()),
        });
    }
    let content = snapshot.read(path)?;
    Ok(ShowOutput {
        repository,
        revision,
        path: path.to_string(),
        kind: "file".to_string(),
        content: Some(content),
        entries: None,
    })
}

pub fn artifact_from_entry(entry: &Entry) -> Artifact {
    Artifact {
        path: if entry.dir {
            format!("{}/", entry.path)
        } else {
            entry.path.clone()
        },
        kind: if entry.dir { "directory" } else { "file" }.to_string(),
        size: if entry.dir { None } else { Some(entry.size) },
    }
}

pub fn split_origin(origin: &str) -> (String, String) {
    if let Some((repo, rev)) = origin.rsplit_once('@') {
        (repo.to_string(), rev.to_string())
    } else {
        (origin.to_string(), String::new())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{AILURA_STANDARD_PATH, list, show};
    use crate::test_support::TempDir;
    use crate::version::snapshot::Snapshot;

    fn snapshot() -> (TempDir, Snapshot) {
        let temp = TempDir::new();
        fs::create_dir_all(temp.path().join(".github/ISSUE_TEMPLATE")).expect("mkdir");
        fs::write(temp.path().join(".github/labels.yml"), "- name: bug\n").expect("write");
        fs::write(
            temp.path().join(".github/ISSUE_TEMPLATE/bug.yml"),
            "name: Bug\n",
        )
        .expect("write");
        fs::write(temp.path().join("CODEOWNERS"), "* @acme").expect("write");

        let snapshot = Snapshot::new("acme/standards@v9.9.9", temp.path().to_path_buf());
        (temp, snapshot)
    }

    #[test]
    fn list_returns_artifacts_without_cli_framework() {
        let (_temp, snapshot) = snapshot();
        let out = list(&snapshot).expect("list");
        assert_eq!(out.repository, "acme/standards");
        assert_eq!(out.revision, "v9.9.9");
        let artifacts: Vec<_> = out.artifacts().collect();
        assert!(artifacts.iter().any(|a| a.path == ".github/labels.yml"));
        assert!(
            artifacts
                .iter()
                .any(|a| a.path == ".github/ISSUE_TEMPLATE/")
        );
        assert!(!artifacts.iter().any(|a| a.path.contains("CODEOWNERS")));
    }

    #[test]
    fn show_returns_file_content() {
        let (_temp, snapshot) = snapshot();
        let out = show(&snapshot, ".github/labels.yml").expect("show");
        assert_eq!(out.kind, "file");
        assert_eq!(out.content.as_deref(), Some("- name: bug\n"));
        assert!(out.entries.is_none());
    }

    #[test]
    fn show_returns_directory_entries() {
        let (_temp, snapshot) = snapshot();
        let out = show(&snapshot, ".github").expect("show");
        assert_eq!(out.kind, "directory");
        let entries = out.entries.expect("entries");
        assert!(entries.iter().any(|e| e.path == ".github/labels.yml"));
    }

    #[test]
    fn list_errors_when_standard_missing() {
        let temp = TempDir::new();
        let snapshot = Snapshot::new("acme/std@v1", temp.path().to_path_buf());
        let err = list(&snapshot).expect_err("missing");
        assert!(err.to_string().contains(AILURA_STANDARD_PATH));
    }
}
