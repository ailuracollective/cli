use crate::Error;
use crate::provision::{self, Transport};
use crate::snapshot::Snapshot;
use crate::source::Source;
use crate::store::Store;

/// Resolved snapshot with the human reference and immutable commit.
#[derive(Debug)]
pub struct Resolved {
    pub snapshot: Snapshot,
    pub reference: String,
    pub commit: String,
}

/// The reference a source names: a tag, `HEAD`, or the remote's latest release.
///
/// Deciding this is policy, so it lives here and not in the transport.
pub fn reference(transport: &dyn Transport, source: &Source) -> Result<String, Error> {
    match source {
        Source::Branch => Ok("HEAD".to_string()),
        Source::Rev(reference) => resolve_version_selector(transport, reference),
        Source::LatestRelease => transport.latest_release(),
    }
}

fn resolve_version_selector(transport: &dyn Transport, selector: &str) -> Result<String, Error> {
    let selector = selector.trim();
    if crate::download::version_policy::looks_like_constraint(selector) {
        let versions = transport.versions()?;
        if let Some(found) =
            crate::download::version_policy::select_matching_version(selector, &versions)
        {
            return Ok(found);
        }
        return Err(Error::NoSuchVersion {
            repo: "standards".to_string(),
            reference: selector.to_string(),
        });
    }
    Ok(selector.to_string())
}

/// Turns a requested version into a materialized snapshot on disk.
///
/// Delegates cache and refresh policy to the provisioner, using the requested
/// repository's namespace. The transport and the store are injected.
pub fn snapshot(
    repo: &str,
    source: &Source,
    transport: &dyn Transport,
    store: &Store,
) -> Result<(Snapshot, String), Error> {
    let resolved = resolve(repo, source, transport, store)?;
    Ok((resolved.snapshot, resolved.reference))
}

/// Resolve and provision a snapshot, returning reference and immutable commit.
pub fn resolve(
    repo: &str,
    source: &Source,
    transport: &dyn Transport,
    store: &Store,
) -> Result<Resolved, Error> {
    let reference = reference(transport, source)?;
    let store = store.for_repository(repo)?;
    let provisioned = provision::ensure(transport, &store, &reference, source.is_mutable())?;
    let commit = provisioned.commit().to_string();
    let path = provisioned.into_path();

    Ok(Resolved {
        snapshot: Snapshot::new(format!("{repo}@{reference}"), path),
        reference,
        commit,
    })
}
