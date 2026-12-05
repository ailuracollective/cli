use std::fs;
use std::path::Path;

use ailura_standard::adoption::Adoption;
use ailura_standard::config::Config;
use ailura_standard::manifest::Manifest;
use ailura_standard::overrides;

use crate::Error;
use crate::application::adoption::{ExistingState, SourcePort, WorkspacePort};
use crate::application::sources::{self, CachePolicy, SourceKind};
use crate::infrastructure::cache::{Snapshot, Store};
use crate::infrastructure::github::sources::GitHubSource;

pub struct FsWorkspace;

impl WorkspacePort for FsWorkspace {
    fn load_existing(&self, root: &Path) -> Result<ExistingState, Error> {
        let legacy_config = Config::load(root)?;
        let legacy_existed = legacy_config.path().is_file();
        let loaded_manifest = Manifest::load(root)?;
        let loaded_overrides = overrides::load(root)?;
        let existing_labels = read_existing_labels(root);
        Ok(ExistingState {
            legacy_config,
            legacy_existed,
            loaded_manifest,
            loaded_overrides,
            existing_labels,
        })
    }

    fn load_snapshot_content(
        &self,
        snapshot: &Snapshot,
        handoff: crate::application::adoption::HandoffSelection,
    ) -> Result<crate::application::adoption::SnapshotContent, Error> {
        let labels_yaml_core = ailura_standard::labels::load_canonical_labels(snapshot.inner())?;
        let handoff_text = if handoff == crate::application::adoption::HandoffSelection::None {
            None
        } else if snapshot.exists("docs/agent-handoff.md") {
            Some(snapshot.read("docs/agent-handoff.md")?)
        } else {
            None
        };
        Ok(crate::application::adoption::SnapshotContent {
            labels_yaml_core,
            handoff_text,
        })
    }

    fn validate_render(
        &self,
        snapshot: &Snapshot,
        adoption: &ailura_standard::adoption::Adoption,
    ) -> Result<(), Error> {
        crate::infrastructure::templates::render::validate(snapshot, adoption)
    }

    fn render_templates(
        &self,
        snapshot: &Snapshot,
        adoption: &ailura_standard::adoption::Adoption,
    ) -> Result<Vec<crate::infrastructure::templates::render::Rendered>, Error> {
        crate::infrastructure::templates::render::render(snapshot, adoption)
    }

    fn write_file(&self, path: &Path, bytes: &[u8]) -> Result<(), Error> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)?;
        Ok(())
    }

    fn migrate_overrides(&self, root: &Path) -> Result<(), Error> {
        let new_path = root.join(overrides::PATH);
        if new_path.exists() {
            return Ok(());
        }
        let legacy = root.join(overrides::LEGACY_PATH);
        if !legacy.is_file() {
            return Ok(());
        }
        let text = fs::read_to_string(&legacy)?;
        let config = ailura_standard::labels::parse_local_config(&text)?;
        if !config.extensions.is_empty() || !config.overrides.is_empty() || !config.drops.is_empty()
        {
            overrides::save(root, &config)?;
        }
        Ok(())
    }

    fn save_legacy_adoption(&self, root: &Path, adoption: &Adoption) -> Result<(), Error> {
        let mut cfg = Config::load(root)?;
        adoption.store(&mut cfg)?;
        Ok(())
    }

    fn plan_materialization(
        &self,
        snapshot: &crate::infrastructure::cache::Snapshot,
        rendered: Vec<crate::infrastructure::templates::render::Rendered>,
        target: &Path,
    ) -> Result<crate::infrastructure::workspace::filesystem::Plan, Error> {
        crate::infrastructure::workspace::filesystem::plan(snapshot, rendered, target)
    }

    fn apply_materialization(
        &self,
        plan: crate::infrastructure::workspace::filesystem::Plan,
        overwrite: bool,
        dry_run: bool,
    ) -> Result<crate::infrastructure::workspace::filesystem::Report, Error> {
        let mut sink: Vec<u8> = Vec::new();
        crate::infrastructure::workspace::filesystem::apply(plan, overwrite, dry_run, &mut sink)
    }
}

fn read_existing_labels(root: &Path) -> Option<String> {
    let path = root.join(".github/labels.yml");
    if path.is_file() {
        fs::read_to_string(path).ok()
    } else {
        None
    }
}

pub struct GitHubSourcePort;

impl SourcePort for GitHubSourcePort {
    fn resolve(
        &self,
        repo: &str,
        source: &SourceKind,
        dry_run: bool,
    ) -> Result<(Snapshot, String, String), Error> {
        let transport =
            GitHubSource::new(repo).map_err(crate::commands::shared::runtime::map_source_error)?;
        let store = Store::open().map_err(crate::commands::shared::runtime::map_cache_error)?;
        let cache = if dry_run {
            CachePolicy::ReadOnly
        } else {
            CachePolicy::ReadWrite
        };
        let resolved = sources::resolve(repo, source, &transport, &store, cache)
            .map_err(crate::commands::shared::runtime::map_source_error)?;
        Ok((resolved.snapshot, resolved.reference, resolved.commit))
    }
}

pub struct FsLockWorkspace;

impl crate::application::locking::LockWorkspacePort for FsLockWorkspace {
    fn load_manifest(
        &self,
        root: &Path,
    ) -> Result<Option<ailura_standard::manifest::LoadedManifest>, Error> {
        Ok(Manifest::load(root)?)
    }

    fn load_overrides(
        &self,
        root: &Path,
    ) -> Result<ailura_standard::overrides::LoadedOverrides, Error> {
        Ok(overrides::load(root)?)
    }

    fn read_optional_text(&self, path: &Path) -> Result<Option<String>, Error> {
        if path.is_file() {
            Ok(Some(fs::read_to_string(path)?))
        } else {
            Ok(None)
        }
    }

    fn load_legacy_config(&self, root: &Path) -> Result<Config, Error> {
        Ok(Config::load(root)?)
    }

    fn save_lockfile(
        &self,
        root: &Path,
        lock: &ailura_standard::lockfile::Lockfile,
    ) -> Result<(), Error> {
        lock.save(root)?;
        Ok(())
    }
}

pub struct GitHubLockSource;

impl crate::application::locking::LockSourcePort for GitHubLockSource {
    fn resolve(
        &self,
        repo: &str,
        source: &SourceKind,
        dry_run: bool,
    ) -> Result<(Snapshot, String, String), Error> {
        let transport =
            GitHubSource::new(repo).map_err(crate::commands::shared::runtime::map_source_error)?;
        let store = Store::open().map_err(crate::commands::shared::runtime::map_cache_error)?;
        let cache = if dry_run {
            CachePolicy::ReadOnly
        } else {
            CachePolicy::ReadWrite
        };
        let resolved = sources::resolve(repo, source, &transport, &store, cache)
            .map_err(crate::commands::shared::runtime::map_source_error)?;
        Ok((resolved.snapshot, resolved.reference, resolved.commit))
    }
}
