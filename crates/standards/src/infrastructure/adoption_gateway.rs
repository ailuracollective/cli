use crate::application::ports::SnapshotLocation;
use crate::domain::source::Source;
use std::fs;
use std::path::Path;

use crate::domain::adoption::AdoptionManifest as Adoption;
use crate::infrastructure::documents::manifest::Manifest;
use crate::infrastructure::documents::overrides;
use crate::infrastructure::migration::legacy_config::Config;

use crate::Error;
use crate::application::adoption::{ExistingState, SourcePort, WorkspacePort};
use crate::application::sources::{self, CachePolicy};
use crate::infrastructure::cache::{Snapshot, Store};
use crate::infrastructure::github::sources::GitHubSource;

pub struct FsWorkspace;

impl WorkspacePort for FsWorkspace {
    fn read_existing_label_bytes(&self, root: &Path) -> Option<Vec<u8>> {
        fs::read(root.join(".github/labels.yml")).ok()
    }

    fn label_codec(&self) -> &dyn crate::application::label_composition::LabelCodec {
        &super::documents::labels::YamlLabels
    }

    fn render_manifest(
        &self,
        draft: &crate::application::adoption::ManifestDraft,
    ) -> Result<String, Error> {
        super::documents::manifest::render_draft(draft)
    }

    fn load_existing(&self, root: &Path) -> Result<ExistingState, Error> {
        let legacy_config = Config::load(root)?;
        let legacy_existed = legacy_config.path().is_file();
        let loaded_manifest = Manifest::load(root)?.map(Into::into);
        let loaded_overrides = overrides::load(root)?.config;
        let existing_labels = read_existing_labels(root);
        Ok(ExistingState {
            legacy_adoption: Adoption::from_config(&legacy_config, ""),
            legacy_repo: legacy_config.text(None, "repo").map(str::to_owned),
            legacy_existed,
            loaded_manifest,
            loaded_overrides,
            existing_labels,
            migrate_legacy_overrides: !root.join(overrides::PATH).exists()
                && root.join(overrides::LEGACY_PATH).is_file(),
        })
    }

    fn load_snapshot_content(
        &self,
        snapshot: &SnapshotLocation,
        handoff: crate::application::adoption::HandoffSelection,
    ) -> Result<crate::application::adoption::SnapshotContent, Error> {
        let snapshot = Snapshot::new(snapshot.origin(), snapshot.root().to_path_buf());
        let labels_yaml_core =
            crate::infrastructure::documents::labels::load_canonical_labels(snapshot.inner())?;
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
        snapshot: &SnapshotLocation,
        adoption: &crate::domain::adoption::AdoptionManifest,
    ) -> Result<(), Error> {
        let snapshot = Snapshot::new(snapshot.origin(), snapshot.root().to_path_buf());
        crate::infrastructure::templates::render::validate(&snapshot, adoption)
    }

    fn render_templates(
        &self,
        snapshot: &SnapshotLocation,
        adoption: &crate::domain::adoption::AdoptionManifest,
    ) -> Result<Vec<crate::application::materialization::Rendered>, Error> {
        let snapshot = Snapshot::new(snapshot.origin(), snapshot.root().to_path_buf());
        crate::infrastructure::templates::render::render(&snapshot, adoption)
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
        let config = crate::infrastructure::documents::local_labels::parse_local_config(&text)?;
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
        snapshot: &SnapshotLocation,
        rendered: Vec<crate::application::materialization::Rendered>,
        target: &Path,
    ) -> Result<crate::application::materialization::Plan, Error> {
        crate::infrastructure::workspace::filesystem::plan(snapshot, rendered, target)
    }

    fn apply_materialization(
        &self,
        plan: crate::application::materialization::Plan,
        overwrite: bool,
        dry_run: bool,
    ) -> Result<crate::application::materialization::Report, Error> {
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
        source: &Source,
        dry_run: bool,
    ) -> Result<(SnapshotLocation, String, String), Error> {
        let transport = GitHubSource::new(repo).map_err(crate::error::map_source_error)?;
        let store = Store::open().map_err(crate::error::map_cache_error)?;
        let cache = if dry_run {
            CachePolicy::ReadOnly
        } else {
            CachePolicy::ReadWrite
        };
        let resolved = sources::resolve_with_ports(repo, source, &transport, &store, cache)
            .map_err(crate::error::map_source_error)?;
        Ok((resolved.snapshot, resolved.reference, resolved.commit))
    }
}

pub struct FsLockWorkspace;

impl crate::application::locking::LockWorkspacePort for FsLockWorkspace {
    fn label_codec(&self) -> &dyn crate::application::label_composition::LabelCodec {
        &super::documents::labels::YamlLabels
    }

    fn load_manifest(&self, root: &Path) -> Result<Option<Manifest>, Error> {
        Ok(Manifest::load(root)?.map(|loaded| loaded.manifest))
    }

    fn load_canonical_labels(
        &self,
        snapshot: &SnapshotLocation,
    ) -> Result<Vec<crate::domain::overrides::Label>, Error> {
        let snapshot = Snapshot::new(snapshot.origin(), snapshot.root().to_path_buf());
        Ok(crate::infrastructure::documents::labels::load_canonical_labels(snapshot.inner())?)
    }

    fn path_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn load_overrides(&self, root: &Path) -> Result<crate::domain::overrides::LocalConfig, Error> {
        Ok(overrides::load(root)?.config)
    }

    fn read_optional_text(&self, path: &Path) -> Result<Option<String>, Error> {
        if path.is_file() {
            Ok(Some(fs::read_to_string(path)?))
        } else {
            Ok(None)
        }
    }

    fn load_legacy_adoption(&self, root: &Path, repo: &str) -> Result<Adoption, Error> {
        Ok(Adoption::from_config(&Config::load(root)?, repo))
    }

    fn save_lockfile(
        &self,
        root: &Path,
        lock: &crate::infrastructure::documents::lockfile::Lockfile,
    ) -> Result<(), Error> {
        lock.save(root)?;
        Ok(())
    }
}
