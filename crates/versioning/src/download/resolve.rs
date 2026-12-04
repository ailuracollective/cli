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
    if looks_like_constraint(selector) {
        let versions = transport.versions()?;
        if let Some(found) = select_matching_version(selector, &versions) {
            return Ok(found);
        }
        return Err(Error::NoSuchVersion {
            repo: "standards".to_string(),
            reference: selector.to_string(),
        });
    }
    Ok(selector.to_string())
}

fn looks_like_constraint(value: &str) -> bool {
    value.starts_with('^')
        || value.starts_with('~')
        || value.starts_with(">=")
        || value.starts_with("<=")
        || value.starts_with('>')
        || value.starts_with('<')
        || value.starts_with('=')
}

fn select_matching_version(constraint: &str, versions: &[String]) -> Option<String> {
    // versions are expected newest-first; pick first match.
    for v in versions {
        if version_matches(constraint, v) {
            return Some(v.clone());
        }
    }
    None
}

fn version_matches(constraint: &str, candidate: &str) -> bool {
    let (op, want) = parse_op(constraint);
    let Some(want) = parse_semver_tuple(want) else {
        return false;
    };
    let cand_norm = candidate.trim().trim_start_matches('v');
    let Some(cand) = parse_semver_tuple(cand_norm) else {
        return false;
    };
    match op {
        "=" | "" => cand == want,
        "^" => {
            if cand < want {
                return false;
            }
            if want.0 != 0 {
                cand.0 == want.0
            } else if want.1 != 0 {
                cand.0 == 0 && cand.1 == want.1
            } else {
                cand.0 == 0 && cand.1 == 0 && cand.2 == want.2
            }
        }
        "~" => {
            if cand < want {
                return false;
            }
            cand.0 == want.0 && cand.1 == want.1
        }
        ">=" => cand >= want,
        "<=" => cand <= want,
        ">" => cand > want,
        "<" => cand < want,
        _ => false,
    }
}

fn parse_op(value: &str) -> (&str, &str) {
    for op in [">=", "<=", "^", "~", "=", ">", "<"] {
        if let Some(rest) = value.strip_prefix(op) {
            return (op, rest.trim());
        }
    }
    ("", value.trim())
}

fn parse_semver_tuple(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.split(['-', '+']).next().unwrap_or(value);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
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

