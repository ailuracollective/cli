use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::RunContext;
use crate::application::sources::{self, CachePolicy, SourceKind};
use crate::infrastructure::cache::{Snapshot, Store};
use crate::infrastructure::github::sources::GitHubSource;
use crate::infrastructure::templates::render;
use crate::infrastructure::workspace::filesystem as materialize;
use crate::standard::manifest::{self, Channel, Manifest};
use crate::standard::overrides::{self};
use ailura_standard::adoption::{self, Adoption};
use ailura_standard::config::Config;
use ailura_standard::domain::adoption::{AdoptionPlan, AdoptionReport};
use ailura_standard::labels::{self};
use ailura_standard::scope::ScopeArgs;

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

impl From<&crate::cli::InitRequest> for CommonRequest {
    fn from(r: &crate::cli::InitRequest) -> Self {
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

impl From<&crate::cli::UpdateRequest> for CommonRequest {
    fn from(r: &crate::cli::UpdateRequest) -> Self {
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
    pub materialize: materialize::Report,
    pub adoption_plan: AdoptionPlan,
    pub adoption: AdoptionReport,
    pub source: ailura_standard::domain::source::ResolvedSource,
    pub warnings: Vec<String>,
}

pub fn run(
    scope: &ScopeArgs,
    _mode: Mode,
    request: &CommonRequest,
    ctx: &mut RunContext<'_>,
) -> Result<EngineResult, Error> {
    let root = &request.path;
    let mut legacy_config = Config::load(root)?;
    let legacy_existed = legacy_config.path().is_file();
    let repo = adoption::resolve_repo(scope.repo.as_deref(), &legacy_config);
    let repo_id =
        ailura_standard::domain::source::RepositoryId::parse(&repo).map_err(|_| Error::Repo {
            value: repo.clone(),
        })?;

    let loaded_manifest = Manifest::load(root)?;
    let mut adoption = if let Some(ref lm) = loaded_manifest {
        adoption_from_manifest(&lm.manifest, &repo, &legacy_config)
    } else {
        Adoption::from_config(&legacy_config, &repo)
    };

    let pinned = pinned_version(scope, &adoption, loaded_manifest.as_ref());
    let source = resolve_source(scope, &pinned, loaded_manifest.as_ref());

    let transport =
        GitHubSource::new(&repo).map_err(crate::commands::shared::runtime::map_source_error)?;
    let store = Store::open().map_err(crate::commands::shared::runtime::map_cache_error)?;
    let cache = if request.dry_run {
        CachePolicy::ReadOnly
    } else {
        CachePolicy::ReadWrite
    };
    let resolved = sources::resolve(&repo, &source, &transport, &store, cache)
        .map_err(crate::commands::shared::runtime::map_source_error)?;

    adoption.version = resolved.reference.clone();
    adoption.repo = repo.clone();

    let mode = cli_core::resolve_mode(
        request.interactive,
        request.non_interactive,
        std::io::IsTerminal::is_terminal(&std::io::stdin()),
    )
    .map_err(|e| Error::Prompt(e.to_string()))?;

    if mode == cli_core::InteractionMode::NonInteractive {
        if request.path.as_os_str().is_empty() {
            return Err(Error::Prompt("path is required".to_string()));
        }
        crate::commands::init::input::flags::fold_common(&mut adoption, request)?;
    } else if !request.dry_run {
        crate::commands::init::ext::prompt::ask_common(
            &mut adoption,
            request,
            scope.rev.is_none(),
        )?;
        crate::commands::init::input::flags::fold_common(&mut adoption, request)?;
    } else {
        crate::commands::init::input::flags::fold_common(&mut adoption, request)?;
    }

    let final_source = if scope.branch {
        SourceKind::Branch
    } else {
        SourceKind::Rev(adoption.version.clone())
    };
    let resolved = if final_source == source {
        resolved
    } else {
        sources::resolve(&repo, &final_source, &transport, &store, cache)
            .map_err(crate::commands::shared::runtime::map_source_error)?
    };
    adoption.version = resolved.reference.clone();
    let resolved_source = ailura_standard::domain::source::ResolvedSource {
        repository: repo_id,
        requested: if scope.branch {
            ailura_standard::domain::source::SourceSelector::Branch
        } else if let Some(r) = &scope.rev {
            ailura_standard::domain::source::SourceSelector::Rev(r.clone())
        } else {
            ailura_standard::domain::source::SourceSelector::LatestRelease
        },
        reference: resolved.reference.clone(),
        commit: resolved.commit.clone(),
        resolved_release: Some(resolved.reference.clone()),
    };

    render::validate(&resolved.snapshot, &adoption)?;

    let (labels_yaml, label_issues) = compose_labels(root, &resolved.snapshot)?;

    let rendered = render::render(&resolved.snapshot, &adoption)?;
    let mut plan = materialize::plan(&resolved.snapshot, rendered, root)?;
    inject_generated_file(&mut plan, ".github/labels.yml", labels_yaml.as_bytes());

    let overwrite = if request.force {
        true
    } else if !plan.conflicts().is_empty() && !request.non_interactive && !request.dry_run {
        // convert to old plan shape not needed; confirm based on conflicts list
        {
            let conflicts = plan.conflicts();
            writeln!(ctx.stderr, "the following files differ from the standard:")?;
            for path in &conflicts {
                writeln!(ctx.stderr, "  {path}")?;
            }
            // non-interactive guard already handled above; in interactive we default to no
            false
        }
    } else {
        false
    };
    let report = materialize::apply(plan, overwrite, request.dry_run, ctx.stderr)?;

    let mut pending = Vec::new();
    pending.extend(label_issues);
    if !request.no_handoff && resolved.snapshot.exists("docs/agent-handoff.md") {
        pending.push(
            "agent-handoff: review and complete remaining implementation instructions".to_string(),
        );
    }
    if !request.dry_run && report.is_clean() {
        write_manifest(
            root,
            &adoption,
            &resolved.reference,
            loaded_manifest.as_ref(),
        )?;
        migrate_overrides(root)?;
        if legacy_existed {
            adoption.store(&mut legacy_config)?;
        }
    }

    for issue in &pending {
        let _ = writeln!(ctx.stderr, "warning: {issue}");
    }

    if !request.dry_run {
        crate::commands::init::ext::handoff::emit_common(&resolved.snapshot, request, ctx)?;
    }

    let adoption_plan = AdoptionPlan {
        manifest: adoption.to_domain(),
    };
    let adoption_report = AdoptionReport {
        applied: !request.dry_run && report.is_clean(),
        warnings: pending.clone(),
    };

    Ok(EngineResult {
        materialize: report,
        adoption_plan,
        adoption: adoption_report,
        source: resolved_source,
        warnings: pending,
    })
}

fn adoption_from_manifest(manifest: &Manifest, repo: &str, legacy: &Config) -> Adoption {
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
    scope: &ScopeArgs,
    adoption: &Adoption,
    loaded: Option<&manifest::LoadedManifest>,
) -> Option<String> {
    if scope.branch {
        return None;
    }
    if let Some(rev) = &scope.rev {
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
    scope: &ScopeArgs,
    pinned: &Option<String>,
    loaded: Option<&manifest::LoadedManifest>,
) -> SourceKind {
    let selector = if scope.branch {
        ailura_standard::domain::source::SourceSelector::Branch
    } else if let Some(rev) = &scope.rev {
        ailura_standard::domain::source::SourceSelector::Rev(rev.clone())
    } else if let Some(lm) = loaded {
        if lm.manifest.is_rolling() {
            ailura_standard::domain::source::SourceSelector::Branch
        } else if let Some(v) = &lm.manifest.source.version {
            ailura_standard::domain::source::SourceSelector::Rev(v.clone())
        } else if let Some(v) = pinned {
            ailura_standard::domain::source::SourceSelector::Rev(v.clone())
        } else {
            ailura_standard::domain::source::SourceSelector::LatestRelease
        }
    } else if let Some(v) = pinned {
        ailura_standard::domain::source::SourceSelector::Rev(v.clone())
    } else {
        ailura_standard::domain::source::SourceSelector::LatestRelease
    };

    match selector {
        ailura_standard::domain::source::SourceSelector::Branch => SourceKind::Branch,
        ailura_standard::domain::source::SourceSelector::Rev(v) => SourceKind::Rev(v),
        ailura_standard::domain::source::SourceSelector::LatestRelease => SourceKind::LatestRelease,
    }
}

fn compose_labels(root: &Path, snapshot: &Snapshot) -> Result<(String, Vec<String>), Error> {
    let core = labels::load_canonical_labels(snapshot.inner())?;
    let loaded_overrides = overrides::load(root)?;
    let mut local = loaded_overrides.config;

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
    reference: &str,
    existing: Option<&manifest::LoadedManifest>,
) -> Result<(), Error> {
    if let Some(existing) = existing {
        let mut doc = existing.document.clone();
        manifest::set_source_channel(
            &mut doc,
            if reference == "HEAD" {
                Channel::Rolling
            } else {
                Channel::Release
            },
        );
        if reference != "HEAD" {
            let v = reference.trim().trim_start_matches('v').to_string();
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

    let manifest = Manifest {
        schema_version: manifest::SCHEMA_VERSION,
        modules: vec!["github-policy".to_string()],
        source: manifest::Source {
            channel: if reference == "HEAD" {
                Channel::Rolling
            } else {
                Channel::Release
            },
            version: if reference == "HEAD" {
                None
            } else {
                Some(reference.trim().trim_start_matches('v').to_string())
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
    if !config.extensions.is_empty() || !config.overrides.is_empty() || !config.drops.is_empty() {
        overrides::save(root, &config)?;
    }
    Ok(())
}
