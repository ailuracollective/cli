use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Extracts a repository `.tar.gz` snapshot into `destination`.
///
/// Rejects paths that would escape `destination`, and ignores only the leading
/// archive root member. Symlinks, hard links and devices are rejected.
pub fn extract_tar_gz(tarball: &[u8], destination: &Path) -> io::Result<()> {
    let decoder = flate2::read::GzDecoder::new(tarball);
    let mut archive = tar::Archive::new(decoder);

    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let relative = sanitize_archive_path(&path)?;

        if relative.as_os_str().is_empty() {
            continue;
        }

        let target = destination.join(&relative);
        if !target.starts_with(destination) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("archive entry escapes extraction root: {}", path.display()),
            ));
        }

        match entry.header().entry_type() {
            tar::EntryType::Directory => fs::create_dir_all(&target)?,
            tar::EntryType::Regular => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut file = fs::File::create(&target)?;
                io::copy(&mut entry, &mut file)?;
            }
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "archive entry has unsupported type {:?}: {}",
                        other,
                        path.display()
                    ),
                ));
            }
        }
    }

    Ok(())
}

fn sanitize_archive_path(path: &Path) -> io::Result<PathBuf> {
    let mut components = path.components();
    // Drop the leading `owner-repo-sha/` member GitHub adds.
    let _root = components.next();
    let mut relative = PathBuf::new();
    for component in components {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("archive entry has invalid path: {}", path.display()),
                ));
            }
        }
    }
    Ok(relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;

    fn tarball(entries: &[(&str, &[u8], tar::EntryType)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let encoder = GzEncoder::new(&mut bytes, Compression::none());
            let mut builder = tar::Builder::new(encoder);
            for (path, data, kind) in entries {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_entry_type(*kind);
                header.set_mode(0o644);
                header.set_cksum();
                builder.append_data(&mut header, path, *data).unwrap();
            }
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }
        bytes
    }

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ailura-archive-test-{name}-{}-{}",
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
    fn extracts_regular_files_and_skips_root() {
        let dir = tempdir("ok");
        let bytes = tarball(&[("root/file.txt", b"hello", tar::EntryType::Regular)]);
        extract_tar_gz(&bytes, &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("file.txt")).unwrap(), "hello");
        let _ = fs::remove_dir_all(dir);
    }


    #[test]
    fn rejects_symlink() {
        let dir = tempdir("symlink");
        let bytes = tarball(&[("root/link", b"target", tar::EntryType::Symlink)]);
        let err = extract_tar_gz(&bytes, &dir).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let _ = fs::remove_dir_all(dir);
    }
}
