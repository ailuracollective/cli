use std::fs;
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ailura-doc-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn manifest_roundtrip_preserves_unknown_keys_and_comments() {
    let dir = tmp("manifest");
    let path = dir.join(".ailura/standards/manifest.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "# top comment\nschema-version = 1\nmodules = [\"github-policy\"]\ncustom_keep = \"yes\"\n\n[source]\nchannel = \"release\"\nversion = \"1.2.3\"\n\n[project]\ntype = \"single\"\n").unwrap();
    let loaded = standards::infrastructure::documents::manifest::Manifest::load(&dir)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.manifest.source.version.as_deref(), Some("1.2.3"));
    // mutate via document
    let mut doc = loaded.document.clone();
    standards::infrastructure::documents::manifest::set_source_version(&mut doc, Some("2.0.0"));
    let out = doc.to_string();
    assert!(out.contains("custom_keep = \"yes\""));
    assert!(out.contains("# top comment"));
    assert!(out.contains("2.0.0"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn lockfile_roundtrip() {
    let dir = tmp("lock");
    let lock = standards::infrastructure::documents::lockfile::Lockfile {
        schema_version: 1,
        modules: vec!["github-policy".to_string()],
        source: standards::infrastructure::documents::lockfile::LockSource {
            version: Some("1.0.0".into()),
            revision: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        },
    };
    let path = lock.save(&dir).unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
    assert!(text.contains("1.0.0"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn overrides_legacy_migration_path_is_readable() {
    let dir = tmp("overrides");
    let legacy = dir.join(".github/standards.local.yml");
    fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    fs::write(
        &legacy,
        "extends:\n  - name: custom\n    color: abcdef\n    description: hi\n",
    )
    .unwrap();
    let loaded = standards::infrastructure::documents::overrides::load(&dir).unwrap();
    // should load without error (format compatibility)
    let _ = loaded;
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn labels_yaml_compatibility() {
    let y = "- name: bug\n  color: ff0000\n  description: Bug\n";
    let labels = standards::infrastructure::documents::labels::parse_manifest(y).unwrap();
    assert_eq!(labels[0].name, "bug");
}
