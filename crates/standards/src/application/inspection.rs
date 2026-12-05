use crate::application::ports::{SnapshotReader, SourceResult};
use serde::Serialize;

/// The standard lives at this path inside the repository.
pub const STANDARD_PATH: &str = ".github";
/// New declarative standards layout.
pub const AILURA_STANDARD_PATH: &str = ".ailura/standards";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Artifact {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListRoot {
    pub path: String,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListOutput {
    pub repository: String,
    pub revision: String,
    pub roots: Vec<ListRoot>,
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
    /// Raw bytes for raw rendering (not serialized).
    #[serde(skip)]
    pub raw_bytes: Option<Vec<u8>>,
}

pub fn split_origin(origin: &str) -> (String, String) {
    if let Some((repo, rev)) = origin.rsplit_once('@') {
        (repo.to_string(), rev.to_string())
    } else {
        (origin.to_string(), String::new())
    }
}

fn artifact_from_entry(entry: &crate::application::ports::SnapshotEntry) -> Artifact {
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

pub fn build_list(snapshot: &dyn SnapshotReader) -> SourceResult<ListOutput> {
    let (repository, revision) = split_origin(snapshot.origin());
    let mut roots = Vec::new();
    let mut listed_any = false;
    for path in [AILURA_STANDARD_PATH, STANDARD_PATH] {
        if snapshot.is_dir(path) {
            let entries = snapshot.list(path)?;
            roots.push(ListRoot {
                path: path.to_string(),
                artifacts: entries.iter().map(artifact_from_entry).collect(),
            });
            listed_any = true;
        }
    }
    if !listed_any {
        return Err(crate::application::ports::SourceError::NotFound {
            path: AILURA_STANDARD_PATH.to_string(),
        });
    }
    Ok(ListOutput {
        repository,
        revision,
        roots,
    })
}

pub fn build_show(snapshot: &dyn SnapshotReader, path: &str) -> SourceResult<ShowOutput> {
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
            raw_bytes: None,
        });
    }
    let bytes = snapshot.read_bytes(path)?;
    let content = String::from_utf8(bytes.clone()).map_err(|_| {
        crate::application::ports::SourceError::NotText {
            path: path.to_string(),
        }
    })?;
    Ok(ShowOutput {
        repository,
        revision,
        path: path.to_string(),
        kind: "file".to_string(),
        content: Some(content),
        entries: None,
        raw_bytes: Some(bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::{SnapshotEntry, SnapshotReader, SourceError, SourceResult};

    struct FakeSnapshot {
        origin: String,
        dirs: Vec<String>,
        files: Vec<(String, Vec<u8>)>,
    }
    impl FakeSnapshot {
        fn new(origin: &str) -> Self {
            Self {
                origin: origin.into(),
                dirs: vec![],
                files: vec![],
            }
        }
        fn with_dir(mut self, p: &str) -> Self {
            self.dirs.push(p.into());
            self
        }
        fn with_file(mut self, p: &str, bytes: &[u8]) -> Self {
            self.files.push((p.into(), bytes.to_vec()));
            self
        }
    }
    impl SnapshotReader for FakeSnapshot {
        fn origin(&self) -> &str {
            &self.origin
        }
        fn is_dir(&self, path: &str) -> bool {
            self.dirs.iter().any(|d| d == path)
        }
        fn list(&self, path: &str) -> SourceResult<Vec<SnapshotEntry>> {
            let prefix = format!("{}/", path.trim_end_matches('/'));
            let mut entries: Vec<SnapshotEntry> = self
                .files
                .iter()
                .filter_map(|(p, b)| {
                    if p.starts_with(&prefix) {
                        let rest = &p[prefix.len()..];
                        if !rest.contains('/') {
                            Some(SnapshotEntry {
                                path: p.clone(),
                                dir: false,
                                size: b.len() as u64,
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                })
                .collect();
            // include subdirs (one level)
            for d in &self.dirs {
                if d.starts_with(&prefix) {
                    let rest = &d[prefix.len()..];
                    if !rest.is_empty() && !rest.contains('/') {
                        entries.push(SnapshotEntry {
                            path: d.clone(),
                            dir: true,
                            size: 0,
                        });
                    }
                }
            }
            entries.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(entries)
        }
        fn read_bytes(&self, path: &str) -> SourceResult<Vec<u8>> {
            self.files
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| SourceError::NotFound {
                    path: path.to_string(),
                })
        }
    }

    #[test]
    fn list_builds_output_without_terminal() {
        let snap = FakeSnapshot::new("acme/standards@v9.9.9")
            .with_dir(".github")
            .with_dir(".github/ISSUE_TEMPLATE")
            .with_file(".github/labels.yml", b"- name: bug\n")
            .with_file(".github/ISSUE_TEMPLATE/bug.yml", b"name: Bug\n");
        let out = build_list(&snap).unwrap();
        assert_eq!(out.repository, "acme/standards");
        assert_eq!(out.revision, "v9.9.9");
        assert!(
            out.roots[0]
                .artifacts
                .iter()
                .any(|a| a.path == ".github/labels.yml")
        );
    }

    #[test]
    fn show_returns_raw_bytes() {
        let snap = FakeSnapshot::new("acme/standards@v1").with_file("CODEOWNERS", b"* @acme");
        let out = build_show(&snap, "CODEOWNERS").unwrap();
        assert_eq!(out.raw_bytes.as_deref(), Some(b"* @acme".as_slice()));
    }

    #[test]
    fn show_missing_path_errors() {
        let snap = FakeSnapshot::new("acme/standards@v1");
        let err = build_show(&snap, "nope").unwrap_err();
        match err {
            SourceError::NotFound { path } => assert_eq!(path, "nope"),
            other => panic!("{other:?}"),
        }
    }
}
