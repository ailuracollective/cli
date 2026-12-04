use crate::Error;
use crate::version::provision::{self, Transport};
use crate::version::snapshot::Snapshot;
use crate::version::source::Source;
use crate::version::store::Store;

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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{reference, resolve, snapshot};
    use crate::Error;
    use crate::test_support::{TempDir, tarball};
    use crate::version::provision::Transport;
    use crate::version::source::Source;
    use crate::version::store::Store;

    struct FakeTransport {
        latest: &'static str,
        contents: &'static str,
        fetches: Cell<u32>,
    }

    impl FakeTransport {
        fn new(latest: &'static str) -> Self {
            Self {
                latest,
                contents: "x\n",
                fetches: Cell::new(0),
            }
        }
    }

    impl Transport for FakeTransport {
        fn latest_release(&self) -> Result<String, Error> {
            Ok(self.latest.to_string())
        }

        fn versions(&self) -> Result<Vec<String>, Error> {
            Ok(vec![self.latest.to_string()])
        }

        fn resolve_commit(&self, _reference: &str) -> Result<String, Error> {
            Ok("a".repeat(40))
        }

        fn fetch(&self, _reference: &str) -> Result<Vec<u8>, Error> {
            self.fetches.set(self.fetches.get() + 1);
            Ok(tarball(&[("root/.github/labels.yml", self.contents)]))
        }
    }

    #[test]
    fn each_source_maps_to_its_reference() {
        let transport = FakeTransport::new("v9.9.9");

        assert_eq!(
            reference(&transport, &Source::LatestRelease).unwrap(),
            "v9.9.9"
        );
        assert_eq!(reference(&transport, &Source::Branch).unwrap(), "HEAD");
        assert_eq!(
            reference(&transport, &Source::Rev("v0.4.0".to_string())).unwrap(),
            "v0.4.0"
        );
    }

    #[test]
    fn the_latest_release_comes_from_the_transport() {
        let transport = FakeTransport::new("v9.9.9");
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));

        let (snapshot, reference) =
            snapshot("acme/std", &Source::LatestRelease, &transport, &store).expect("snapshot");

        assert_eq!(reference, "v9.9.9");
        assert_eq!(snapshot.origin(), "acme/std@v9.9.9");
        assert_eq!(snapshot.read(".github/labels.yml").unwrap(), "x\n");
    }

    #[test]
    fn resolve_returns_commit() {
        let transport = FakeTransport::new("v9.9.9");
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));

        let resolved =
            resolve("acme/std", &Source::LatestRelease, &transport, &store).expect("resolve");
        assert_eq!(resolved.reference, "v9.9.9");
        assert_eq!(resolved.commit, "a".repeat(40));
    }

    #[test]
    fn an_immutable_reference_is_fetched_once_and_reused() {
        let transport = FakeTransport::new("v9.9.9");
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let source = Source::Rev("v1.0.0".to_string());

        snapshot("acme/std", &source, &transport, &store).expect("first");
        snapshot("acme/std", &source, &transport, &store).expect("second");

        assert_eq!(transport.fetches.get(), 1);
    }

    #[test]
    fn repositories_with_the_same_reference_do_not_share_snapshots() {
        let first = FakeTransport::new("v1");
        let second = FakeTransport {
            contents: "other\n",
            ..FakeTransport::new("v1")
        };
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));
        let source = Source::Rev("v1".to_string());

        let (original, _) = snapshot("acme/first", &source, &first, &store).unwrap();
        let (other, _) = snapshot("acme/second", &source, &second, &store).unwrap();

        assert_eq!(other.origin(), "acme/second@v1");
        assert_eq!(other.read(".github/labels.yml").unwrap(), "other\n");
        assert_eq!(original.read(".github/labels.yml").unwrap(), "x\n");
        assert_eq!(second.fetches.get(), 1);
    }

    #[test]
    fn a_branch_reuses_the_same_immutable_commit() {
        let transport = FakeTransport::new("v9.9.9");
        let temp = TempDir::new();
        let store = Store::at(temp.path().join("versions"));

        let (first, _) = snapshot("acme/std", &Source::Branch, &transport, &store).expect("first");
        let (second, _) =
            snapshot("acme/std", &Source::Branch, &transport, &store).expect("second");

        assert_eq!(first.origin(), "acme/std@HEAD");
        assert_eq!(second.origin(), "acme/std@HEAD");
        assert_eq!(transport.fetches.get(), 1);
    }
}
