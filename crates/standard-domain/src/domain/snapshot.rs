use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// One entry inside a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub dir: bool,
    pub size: u64,
}

/// A version materialized on disk.
#[derive(Debug, Clone)]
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
        self.resolve(path).is_ok_and(|p| p.is_dir())
    }

    pub fn exists(&self, path: &str) -> bool {
        self.resolve(path).is_ok_and(|p| p.exists())
    }

    /// Every file at or under `path`, as repository-relative paths.
    pub fn walk(&self, path: &str) -> io::Result<Vec<String>> {
        let relative = trim(path).to_string();
        let mut files = Vec::new();
        let absolute = self.resolve(&relative)?;
        self.collect(&absolute, &relative, &mut files)?;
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
            let meta = fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("symlink not allowed in snapshot: {child}"),
                ));
            }
            if meta.is_dir() {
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
        let absolute = self.resolve(relative)?;
        let meta = fs::symlink_metadata(&absolute).map_err(|e| map_not_found(e, relative))?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("symlink not allowed in snapshot: {relative}"),
            ));
        }
        fs::read(&absolute).map_err(|e| map_not_found(e, relative))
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
        let absolute = self.resolve(relative)?;
        let meta = fs::symlink_metadata(&absolute).map_err(|e| map_not_found(e, relative))?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("symlink not allowed in snapshot: {relative}"),
            ));
        }
        if meta.is_file() {
            return Ok(vec![Entry {
                path: relative.to_string(),
                dir: false,
                size: meta.len(),
            }]);
        }
        if !meta.is_dir() {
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
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("symlink not allowed in snapshot: {child}"),
                ));
            }
            out.push(Entry {
                path: child,
                dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn resolve(&self, path: &str) -> io::Result<PathBuf> {
        let relative = sanitize_relative_path(path)?;
        let absolute = self.root.join(&relative);
        // Lexical containment is enough here because we also reject symlinks.
        if !absolute.starts_with(&self.root) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("path escapes snapshot root: {path}"),
            ));
        }
        Ok(absolute)
    }
}

fn sanitize_relative_path(path: &str) -> io::Result<PathBuf> {
    let mut out = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir | Component::Prefix(_) => {}
            Component::RootDir | Component::ParentDir => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid snapshot path: {path}"),
                ));
            }
        }
    }
    Ok(out)
}

fn map_not_found(err: io::Error, relative: &str) -> io::Error {
    if err.kind() == io::ErrorKind::NotFound {
        io::Error::new(io::ErrorKind::NotFound, format!("not found: {relative}"))
    } else {
        err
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ailura-snapshot-test-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_parent_dir_escape() {
        let dir = tempdir("escape");
        let snap = Snapshot::new("o/r@v", dir.clone());
        let err = snap.read("../secret").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let _ = fs::remove_dir_all(dir);
    }
}
