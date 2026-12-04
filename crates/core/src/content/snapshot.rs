use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One entry inside a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub dir: bool,
    pub size: u64,
}

/// A version materialized on disk.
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

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn is_dir(&self, path: &str) -> bool {
        self.root.join(trim(path)).is_dir()
    }

    pub fn exists(&self, path: &str) -> bool {
        self.root.join(trim(path)).exists()
    }

    /// Every file at or under `path`, as repository-relative paths.
    pub fn walk(&self, path: &str) -> io::Result<Vec<String>> {
        let relative = trim(path).to_string();
        let mut files = Vec::new();
        self.collect(&self.root.join(&relative), &relative, &mut files)?;
        files.sort();
        Ok(files)
    }

    fn collect(&self, absolute: &Path, relative: &str, files: &mut Vec<String>) -> io::Result<()> {
        if absolute.is_file() {
            files.push(relative.to_string());
            return Ok(());
        }

        if !absolute.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("not found: {relative}"),
            ));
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

    /// Raw bytes of a file.
    pub fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        let relative = trim(path);
        fs::read(self.root.join(relative)).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                io::Error::new(io::ErrorKind::NotFound, format!("not found: {relative}"))
            } else {
                e
            }
        })
    }

    pub fn read(&self, path: &str) -> io::Result<String> {
        let bytes = self.read_bytes(path)?;
        String::from_utf8(bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("not utf-8: {}", trim(path)),
            )
        })
    }

    pub fn list(&self, path: &str) -> io::Result<Vec<Entry>> {
        let relative = trim(path);
        let absolute = self.root.join(relative);
        if absolute.is_file() {
            let meta = fs::metadata(&absolute)?;
            return Ok(vec![Entry {
                path: relative.to_string(),
                dir: false,
                size: meta.len(),
            }]);
        }
        if !absolute.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("not found: {relative}"),
            ));
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&absolute)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = join(relative, &name);
            let meta = entry.metadata()?;
            out.push(Entry {
                path: child,
                dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }
}

fn trim(path: &str) -> &str {
    path.trim_matches('/')
}

fn join(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_string()
    } else {
        format!("{base}/{name}")
    }
}
