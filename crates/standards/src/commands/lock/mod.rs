use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::application::sources::{self, CachePolicy, SourceKind};
use crate::cli::{LockRequest, Standards};
use crate::infrastructure::cache::Store;
use crate::infrastructure::github::sources::GitHubSource;
use crate::standard::labels;
use crate::standard::lockfile::{self, LockSource, Lockfile};
use crate::standard::manifest::{self, Manifest};
use crate::standard::overrides;

#[derive(Debug, Clone, Serialize)]
pub struct LockOutput {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub written: bool,
    pub pending: Vec<String>,
}

pub fn run(
    group: &Standards,
    request: &LockRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let root = &request.path;
    let Some(loaded) = Manifest::load(root)? else {
        return Err(Error::Config {
            path: root.join(manifest::PATH).display().to_string(),
            reason: "manifest.toml not found; run `standards init` first".to_string(),
        });
    };

    let repo = group.repo().to_string();
    let transport =
        GitHubSource::new(&repo).map_err(crate::commands::shared::runtime::map_source_error)?;
    let store = Store::open().map_err(crate::commands::shared::runtime::map_cache_error)?;
    let source = if group.branch {
        SourceKind::Branch
    } else if let Some(rev) = &group.rev {
        SourceKind::Rev(rev.clone())
    } else if loaded.manifest.is_rolling() {
        SourceKind::Branch
    } else if let Some(v) = &loaded.manifest.source.version {
        SourceKind::Rev(v.clone())
    } else {
        SourceKind::LatestRelease
    };

    let cache = if request.dry_run {
        CachePolicy::ReadOnly
    } else {
        CachePolicy::ReadWrite
    };
    let resolved = sources::resolve(&repo, &source, &transport, &store, cache)
        .map_err(crate::commands::shared::runtime::map_source_error)?;

    let core = labels::load_canonical_labels(resolved.snapshot.inner())?;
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
            version: resolved_version,
            revision: resolved.commit.clone(),
        },
    };

    let mut written = false;
    if !request.dry_run {
        lock.save(root)?;
        written = true;
    }

    let out = LockOutput {
        command: "lock",
        path: root.display().to_string(),
        dry_run: request.dry_run,
        written,
        pending: pending.clone(),
    };
    if ctx.format == cli_core::OutputFormat::Json {
        cli_core::output::write_json_line(ctx.stdout, &out)
            .map_err(|e| Error::Remote(e.to_string()))?;
    } else {
        if out.dry_run {
            writeln!(ctx.stdout, "dry-run: lock evaluated for {}", out.path)?;
        } else {
            writeln!(ctx.stdout, "locked standards in {}", out.path)?;
        }
        for p in &out.pending {
            writeln!(ctx.stderr, "warning: {p}")?;
        }
    }
    Ok(())
}
