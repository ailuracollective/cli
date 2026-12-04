use std::path::Path;

use crate::Error;

/// Extracts a repository `.tar.gz` snapshot into `destination`.
pub fn extract(tarball: &[u8], destination: &Path) -> Result<(), Error> {
    cli_core::content::archive::extract_tar_gz(tarball, destination).map_err(Error::Io)
}
