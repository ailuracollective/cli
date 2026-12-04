use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::cli::{InitRequest, UpdateRequest};
use crate::standard::adoption::{self, Adoption};
use crate::standard::config::Config;
use crate::standard::labels::{self};
use crate::standard::manifest::{self, Channel, Manifest};
use crate::standard::materialize::{self, Report as MaterializeReport};
use crate::standard::overrides::{self};
use crate::standard::render;
use crate::version::resolve::{self, Resolved};
use crate::version::source::Source;
use crate::version::store::Store;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Init,
    Update,
}

#[derive(Debug, Clone)]
pub struct CommonRequest {
    pub path: PathBuf,
    pub non_interactive: bool,
    pub interactive: bool,
    pub codeowners: Vec<String>,
    pub no_codeowners: bool,
    pub policy: bool,
    pub no_policy: bool,
    pub status_comment: bool,
    pub no_status_comment: bool,
    pub comment_author: Option<String>,
    pub comment_token: Option<String>,
    pub release: bool,
    pub no_release: bool,
    pub deploy: bool,
    pub no_deploy: bool,
    pub conventions: bool,
    pub no_conventions: bool,
    pub dry_run: bool,
    pub force: bool,
    pub clipboard: bool,
    pub no_handoff: bool,
}

impl From<&InitRequest> for CommonRequest {
    fn from(r: &InitRequest) -> Self {
        Self {
            path: r.path.clone(),
            non_interactive: r.non_interactive,
            interactive: r.interactive,
            codeowners: r.codeowners.clone(),
            no_codeowners: r.no_codeowners,
            policy: r.policy,
            no_policy: r.no_policy,
            status_comment: r.status_comment,
            no_status_comment: r.no_status_comment,
            comment_author: r.comment_author.clone(),
            comment_token: r.comment_token.clone(),
            release: r.release,
            no_release: r.no_release,
            deploy: r.deploy,
            no_deploy: r.no_deploy,
            conventions: r.conventions,
            no_conventions: r.no_conventions,
            dry_run: r.dry_run,
            force: r.force,
            clipboard: r.clipboard,
            no_handoff: r.no_handoff,
        }
    }
}

impl From<&UpdateRequest> for CommonRequest {
    fn from(r: &UpdateRequest) -> Self {
        Self {
            path: r.path.clone(),
            non_interactive: r.non_interactive,
            interactive: r.interactive,
            codeowners: r.codeowners.clone(),
            no_codeowners: r.no_codeowners,
            policy: r.policy,
            no_policy: r.no_policy,
            status_comment: r.status_comment,
            no_status_comment: r.no_status_comment,
            comment_author: r.comment_author.clone(),
            comment_token: r.comment_token.clone(),
            release: r.release,
            no_release: r.no_release,
            deploy: r.deploy,
            no_deploy: r.no_deploy,
            conventions: r.conventions,
            no_conventions: r.no_conventions,
            dry_run: r.dry_run,
            force: r.force,
            clipboard: r.clipboard,
            no_handoff: r.no_handoff,
        }
    }
}

pub struct EngineResult {
    pub materialize: MaterializeReport,
    pub warnings: Vec<String>,
}

pub fn run(
    group: &crate::cli::Standards,
    _mode: Mode,
    request: &CommonRequest,
    ctx: &mut crate::RunContext<'_>,
) -> Result<EngineResult, Error> {
    let root = &request.path;
    let mut legacy_config = Config::load(root)?;
    let legacy_existed = legacy_config.path().is_file();
    let repo = adoption::resolve_repo(group.repo.as_deref(), &legacy_config);

    // Load new manifest if present, otherwise build from legacy.
    let loaded_manifest = Manifest::load(root)?;
    let mut adoption = if let Some(ref lm) = loaded_manifest {
        adoption_from_manifest(&lm.manifest, &repo, &legacy_config)
    } else {
        Adoption::from_config(&legacy_config, &repo)
    };

    // Determine version/reference.
    let pinned = pinned_version(group, &adoption, loaded_manifest.as_ref());
    let source = resolve_source(group, &pinned, loaded_manifest.as_ref());

    let transport = crate::GitHub::new(&repo)?;
    let store = Store::open()?;
    let resolved = resolve::resolve(&repo, &source, &transport, &store)?;

    adoption.version = resolved.reference.clone();
    adoption.repo = repo.clone();

    // Fold flags/prompts.
    let mode = ailura_core::resolve_mode(
        request.interactive,
        request.non_interactive,
        std::io::IsTerminal::is_terminal(&std::io::stdin()),
    )
    .map_err(|e| Error::Prompt(e.to_string()))?;
    match mode {
        ailura_core::InteractionMode::NonInteractive => {
            crate::commands::init::flags::fold_common(&mut adoption, request)?;
        }
        ailura_core::InteractionMode::Interactive => {
            crate::commands::init::prompt::ask_common(&mut adoption, request, group.rev.is_none())?;
            crate::commands::init::flags::fold_common(&mut adoption, request)?;
        }
    }

    // Resolve again if version changed by prompt (branch case handled above).
    let final_source = if group.branch {
        Source::Branch
    } else {
        Source::Rev(adoption.version.clone())
    };
    let resolved = if final_source == source {
        resolved
    } else {
        resolve::resolve(&repo, &final_source, &transport, &store)?
    };
    adoption.version = resolved.reference.clone();

    render::validate(&resolved.snapshot, &adoption)?;

    // Compose labels and generate .github/labels.yml
    let (labels_yaml, label_issues) = compose_labels(root, &resolved)?;

    // Plan artifacts
    let mut plan = materialize::plan(&resolved.snapshot, &adoption, root)?;
    // Inject generated labels.yml into plan
    inject_generated_file(&mut plan, ".github/labels.yml", labels_yaml.as_bytes());

    let overwrite = if request.force {
        true
    } else if request.non_interactive || plan.conflicts().is_empty() {
        false
    } else {
        crate::commands::init::prompt::confirm_overwrite(&plan, ctx.stderr)?
    };
    let report = materialize::apply(plan, overwrite, request.dry_run, ctx.stderr)?;

    let mut pending = Vec::new();
    pending.extend(label_issues);
    // If handoff exists and no_handoff is false, it's a pending adaptation signal.
    if !request.no_handoff && resolved.snapshot.exists("docs/agent-handoff.md") {
        pending.push(
            "agent-handoff: review and complete remaining implementation instructions".to_string(),
        );
    }
    if !request.dry_run && report.is_clean() {
        write_manifest(root, &adoption, &resolved, loaded_manifest.as_ref())?;
        migrate_overrides(root)?;
        if legacy_existed {
            adoption.store(&mut legacy_config)?;
        }
    }

    for issue in &pending {
        let _ = writeln!(ctx.stderr, "warning: {issue}");
    }

    if !request.dry_run {
        crate::commands::init::handoff::emit_common(&resolved.snapshot, request, ctx)?;
    }

    Ok(EngineResult {
        materialize: report,
        warnings: pending,
    })
}

fn adoption_from_manifest(manifest: &Manifest, repo: &str, legacy: &Config) -> Adoption {
    // Start from legacy config to preserve decisions not represented in manifest schema,
    // then overlay manifest-declared values.
    let mut a = Adoption::from_config(legacy, repo);
    a.repo = repo.to_string();
    if let Some(v) = &manifest.source.version {
        a.version = v.clone();
    }
    a.release = match manifest.release.mode {
        manifest::ReleaseMode::Disabled => "none".to_string(),
        manifest::ReleaseMode::Grouped | manifest::ReleaseMode::Independent => {
            "release-please".to_string()
        }
    };
    a.deploy = manifest.deploy.enabled;
    a
}

fn pinned_version(
    group: &crate::cli::Standards,
    adoption: &Adoption,
    loaded: Option<&manifest::LoadedManifest>,
) -> Option<String> {
    if group.branch {
        return None;
    }
    if let Some(rev) = &group.rev {
        return Some(rev.clone());
    }
    if let Some(lm) = loaded {
        if let Some(v) = &lm.manifest.source.version {
            return Some(v.clone());
        }
        if lm.manifest.is_rolling() {
            return None;
        }
    }
    adoption.pinned_version().map(str::to_string)
}

fn resolve_source(
    group: &crate::cli::Standards,
    pinned: &Option<String>,
    loaded: Option<&manifest::LoadedManifest>,
) -> Source {
    if group.branch {
        return Source::Branch;
    }
    if let Some(rev) = &group.rev {
        return Source::Rev(rev.clone());
    }
    if let Some(lm) = loaded {
        if lm.manifest.is_rolling() {
            return Source::Branch; // rolling follows default branch; resolved each run
        }
        if let Some(v) = &lm.manifest.source.version {
            return Source::Rev(v.clone());
        }
    }
    if let Some(v) = pinned {
        return Source::Rev(v.clone());
    }
    Source::LatestRelease
}

fn compose_labels(root: &Path, resolved: &Resolved) -> Result<(String, Vec<String>), Error> {
    let core = labels::load_canonical_labels(&resolved.snapshot)?;
    let loaded_overrides = overrides::load(root)?;
    let mut local = loaded_overrides.config;

    // Preserve existing repository-specific label extensions from the final local labels.yml.
    let existing_labels_path = root.join(".github/labels.yml");
    if existing_labels_path.is_file() {
        if let Ok(text) = fs::read_to_string(&existing_labels_path) {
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
    // Collisions are reported; we still try to compose (report, don't silently overwrite config).
    let managed = labels::effective_labels(&core, &local)?;
    let yaml = labels::render_yaml(&managed);
    Ok((yaml, collisions))
}

fn inject_generated_file(plan: &mut materialize::Plan, path: &str, bytes: &[u8]) {
    plan.inject(path.to_string(), bytes.to_vec());
}

fn write_manifest(
    root: &Path,
    adoption: &Adoption,
    resolved: &Resolved,
    existing: Option<&manifest::LoadedManifest>,
) -> Result<(), Error> {
    if let Some(existing) = existing {
        // Update existing manifest in place.
        let mut doc = existing.document.clone();
        manifest::set_source_channel(
            &mut doc,
            if resolved.reference == "HEAD" {
                Channel::Rolling
            } else {
                Channel::Release
            },
        );
        if resolved.reference != "HEAD" {
            let v = resolved
                .reference
                .trim()
                .trim_start_matches('v')
                .to_string();
            manifest::set_source_version(&mut doc, Some(&v));
        } else {
            manifest::set_source_version(&mut doc, None);
        }
        let path = root.join(manifest::PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, doc.to_string())?;
        return Ok(());
    }

    // Create new manifest from adoption.
    let manifest = Manifest {
        schema_version: manifest::SCHEMA_VERSION,
        modules: vec!["github-policy".to_string()],
        source: manifest::Source {
            channel: if resolved.reference == "HEAD" {
                Channel::Rolling
            } else {
                Channel::Release
            },
            version: if resolved.reference == "HEAD" {
                None
            } else {
                Some(
                    resolved
                        .reference
                        .trim()
                        .trim_start_matches('v')
                        .to_string(),
                )
            },
        },
        project: manifest::Project {
            project_type: "single".to_string(),
        },
        module_options: Vec::new(),
        release: manifest::Release {
            mode: if adoption.uses_release_please() {
                manifest::ReleaseMode::Grouped
            } else {
                manifest::ReleaseMode::Disabled
            },
        },
        publish: manifest::Capability { enabled: false },
        deploy: manifest::Capability {
            enabled: adoption.deploy,
        },
    };
    Manifest::save_new(root, &manifest)?;
    Ok(())
}

fn migrate_overrides(root: &Path) -> Result<(), Error> {
    let new_path = root.join(overrides::PATH);
    if new_path.exists() {
        return Ok(());
    }
    let legacy = root.join(overrides::LEGACY_PATH);
    if !legacy.is_file() {
        return Ok(());
    }
    let text = fs::read_to_string(&legacy)?;
    let config = labels::parse_local_config(&text)?;
    // Only write if there's actual content to migrate
    if !config.extensions.is_empty() || !config.overrides.is_empty() || !config.drops.is_empty() {
        overrides::save(root, &config)?;
    }
    Ok(())
}
