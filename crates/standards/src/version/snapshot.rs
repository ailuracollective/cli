use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

/// One entry inside a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub dir: bool,
    pub size: u64,
}

/// A standard version materialized on disk.
///
/// This is the only type commands read a version through: it owns both the
/// filesystem root and the human readable origin, so nothing has to be cloned or
/// modelled twice to print a header.
#[derive(Debug)]
pub struct Snapshot {
    origin: String,
    root: PathBuf,
}

impl Snapshot {
    pub fn new(origin: impl Into<String>, root: PathBuf) -> Self {
        Self {
            origin: origin.into(),
            root,
        }
    }

    /// `owner/name@reference`.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn is_dir(&self, path: &str) -> bool {
        self.root.join(trim(path)).is_dir()
    }

    pub fn exists(&self, path: &str) -> bool {
        self.root.join(trim(path)).exists()
    }

    /// Every file at or under `path`, as repository-relative paths.
    pub fn walk(&self, path: &str) -> Result<Vec<String>, Error> {
        let relative = trim(path).to_string();
        let mut files = Vec::new();
        self.collect(&self.root.join(&relative), &relative, &mut files)?;
        files.sort();
        Ok(files)
    }

    fn collect(
        &self,
        absolute: &Path,
        relative: &str,
        files: &mut Vec<String>,
    ) -> Result<(), Error> {
        if absolute.is_file() {
            files.push(relative.to_string());
            return Ok(());
        }

        if !absolute.is_dir() {
            return Err(Error::NotFound {
                path: relative.to_string(),
            });
        }

        for entry in fs::read_dir(absolute)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = join(relative, &name);
            let path = entry.path();
            if path.is_dir() {
                self.collect(&path, &child, files)?;
            } else {
                files.push(child);
            }
        }

        Ok(())
    }

    /// Raw bytes of a file, for artifacts that are not UTF-8.
    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>, Error> {
        let relative = trim(path);
        fs::read(self.root.join(relative)).map_err(|_| Error::NotFound {
            path: relative.to_string(),
        })
    }

    pub fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let relative = trim(path);
        let target = self.root.join(relative);

        if !target.is_dir() {
            return Err(Error::NotFound {
                path: relative.to_string(),
            });
        }

        let mut entries = Vec::new();
        for entry in fs::read_dir(&target)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let metadata = entry.metadata()?;
            entries.push(Entry {
                path: join(relative, &name),
                dir: metadata.is_dir(),
                size: metadata.len(),
            });
        }

        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(entries)
    }

    pub fn read(&self, path: &str) -> Result<String, Error> {
        let relative = trim(path);
        let target = self.root.join(relative);

        fs::read_to_string(&target).map_err(|err| {
            if err.kind() == std::io::ErrorKind::InvalidData {
                Error::NotText {
                    path: relative.to_string(),
                }
            } else {
                Error::NotFound {
                    path: relative.to_string(),
                }
            }
        })
    }
}

fn trim(path: &str) -> &str {
    path.trim_matches('/')
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::Snapshot;
    use crate::test_support::TempDir;

    fn snapshot() -> (TempDir, Snapshot) {
        let temp = TempDir::new();
        fs::create_dir_all(temp.path().join(".github/ISSUE_TEMPLATE")).expect("mkdir");
        fs::write(temp.path().join(".github/labels.yml"), "- name: bug\n").expect("write");
        fs::write(
            temp.path().join(".github/ISSUE_TEMPLATE/bug.yml"),
            "name: Bug\n",
        )
        .expect("write");

        let snapshot = Snapshot::new("acme/standards@v1.0.0", temp.path().to_path_buf());
        (temp, snapshot)
    }

    #[test]
    fn reads_a_file() {
        let (_temp, snapshot) = snapshot();
        assert_eq!(snapshot.origin(), "acme/standards@v1.0.0");
        assert_eq!(
            snapshot.read(".github/labels.yml").expect("read"),
            "- name: bug\n"
        );
    }

    #[test]
    fn lists_a_directory_with_repository_relative_paths() {
        let (_temp, snapshot) = snapshot();

        let entries = snapshot.list(".github").expect("list");

        let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths, vec![".github/ISSUE_TEMPLATE", ".github/labels.yml"]);
        assert!(entries[0].dir);
        assert!(!entries[1].dir);
        assert_eq!(entries[1].size, "- name: bug\n".len() as u64);
    }

    #[test]
    fn distinguishes_directories_from_files() {
        let (_temp, snapshot) = snapshot();
        assert!(snapshot.is_dir(".github"));
        assert!(!snapshot.is_dir(".github/labels.yml"));
        assert!(!snapshot.is_dir(".github/nope"));
    }

    #[test]
    fn a_missing_path_is_reported_as_not_found() {
        let (_temp, snapshot) = snapshot();
        let err = snapshot
            .read(".github/nope.yml")
            .expect_err("must not resolve");
        assert_eq!(err.to_string(), "not found on the remote: .github/nope.yml");
    }
}
