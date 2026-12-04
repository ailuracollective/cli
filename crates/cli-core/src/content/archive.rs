use std::fs;
use std::path::{Component, Path, PathBuf};

/// Extracts a repository `.tar.gz` snapshot into `destination`.
///
/// This is the only place that touches untrusted archive bytes, so it is also
/// the only place that has to defend against them: the leading
/// `owner-repo-sha/` member is dropped, only plain path components survive, and
/// symlinks or devices are never materialized.
pub fn extract_tar_gz(tarball: &[u8], destination: &Path) -> std::io::Result<()> {
    let decoder = flate2::read::GzDecoder::new(tarball);
    let mut archive = tar::Archive::new(decoder);

    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();

        let relative: PathBuf = path
            .components()
            .skip(1)
            .filter_map(|component| match component {
                Component::Normal(part) => Some(part),
                _ => None,
            })
            .collect();

        if relative.as_os_str().is_empty() {
            continue;
        }

        let target = destination.join(&relative);
        match entry.header().entry_type() {
            tar::EntryType::Directory => fs::create_dir_all(&target)?,
            tar::EntryType::Regular => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut file = fs::File::create(&target)?;
                std::io::copy(&mut entry, &mut file)?;
            }
            // Symlinks, hard links and devices are deliberately not materialized.
            _ => {}
        }
    }

    Ok(())
}
