use std::io::Write;

use crate::Error;
use crate::cli::{LockRequest, Standards};
use crate::standard::labels;
use crate::standard::lockfile::{self, LockSource, Lockfile};
use crate::standard::manifest::{self, Manifest};
use crate::standard::overrides;
use crate::version::resolve;
use crate::version::source::Source;
use crate::version::store::Store;

pub fn run(group: &Standards, request: &LockRequest, stdout: &mut impl Write) -> Result<(), Error> {
    let root = &request.path;
    let Some(loaded) = Manifest::load(root)? else {
        return Err(Error::Config {
            path: root.join(manifest::PATH).display().to_string(),
            reason: "manifest.toml not found; run `standards init` first".to_string(),
        });
    };

    let repo = group.repo().to_string();
    let transport = crate::GitHub::new(&repo)?;
    let store = Store::open()?;
    let source = if group.branch {
        Source::Branch
    } else if let Some(rev) = &group.rev {
        Source::Rev(rev.clone())
    } else if loaded.manifest.is_rolling() {
        Source::Branch
    } else if let Some(v) = &loaded.manifest.source.version {
        Source::Rev(v.clone())
    } else {
        Source::LatestRelease
    };

    let resolved = resolve::resolve(&repo, &source, &transport, &store)?;

    // Compose labels to detect collisions/pending issues.
    let core = labels::load_canonical_labels(&resolved.snapshot)?;
    let mut local = overrides::load(root)?.config;
    let existing_labels_path = root.join(".github/labels.yml");
    if existing_labels_path.is_file() {
        if let Ok(text) = std::fs::read_to_string(&existing_labels_path) {
            if let Ok(existing) = labels::parse_manifest(&text) {
                for label in existing {
                    let in_core = core
                        .iter()
                        .any(|c| c.name.eq_ignore_ascii_case(&label.name));
                    let in_extensions = local
                        .extensions
                        .iter()
                        .any(|e| e.name.eq_ignore_ascii_case(&label.name));
                    let dropped = local
                        .drops
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(&label.name));
                    if !in_core && !in_extensions && !dropped {
                        local.extensions.push(label);
                    }
                }
            }
        }
    }
    let collisions = labels::detect_collisions(&core, &local);
    let _managed = labels::effective_labels(&core, &local)?;

    let mut pending: Vec<String> = Vec::new();
    pending.extend(collisions.iter().map(|c| format!("label-collision: {c}")));

    // Required local artifacts must be present.
    let legacy_config = crate::standard::config::Config::load(root)?;
    let adoption = crate::standard::adoption::Adoption::from_config(&legacy_config, &repo);
    for artifact in crate::standard::catalog::ARTIFACTS {
        if crate::standard::catalog::installed(artifact, &adoption)
            && !root.join(artifact.path).exists()
        {
            pending.push(format!(
                "{} is missing; run standards init/update",
                artifact.path
            ));
        }
    }

    let generated_yaml = labels::render_yaml(&_managed);
    let labels_path = root.join(".github/labels.yml");
    if labels_path.is_file() {
        let existing = std::fs::read_to_string(&labels_path)?;
        if existing != generated_yaml {
            pending.push(
                ".github/labels.yml differs from composed output; run standards update".to_string(),
            );
        }
    } else {
        pending.push(".github/labels.yml is missing; run standards init/update".to_string());
    }

    let resolved_version = if loaded.manifest.is_rolling() {
        None
    } else {
        Some(
            resolved
                .reference
                .trim()
                .trim_start_matches('v')
                .to_string(),
        )
    };

    let lock = Lockfile {
        schema_version: lockfile::SCHEMA_VERSION,
        modules: {
            let mut m = loaded.manifest.modules.clone();
            m.sort();
            m.dedup();
            m
        },
        source: LockSource {
            version: resolved_version.clone(),
            revision: resolved.commit.clone(),
        },
    };

    if !pending.is_empty() {
        for issue in &pending {
            let _ = writeln!(stdout, "pending: {issue}");
        }
        return Err(Error::Remote(format!(
            "adoption has unresolved pending adaptations; lock not finalized: {}",
            pending.join("; ")
        )));
    }

    if request.dry_run {
        writeln!(stdout, "dry run: would write {}", lockfile::PATH)?;
        return Ok(());
    }

    lock.save(root)?;
    writeln!(stdout, "wrote {}", lockfile::PATH)?;
    Ok(())
}
