//! Declarative adoption manifest (`.ailura/standards/manifest.toml`).
//!
//! Schema v1 follows the Standards repository adoption-manifest contract:
//! required `schema-version`, `modules`, `[source]`, `[project]`; optional
//! `[module-options]`, `[release]`, `[publish]`, `[deploy]`.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::Error;

pub use crate::domain::manifest::{
    Capability, Channel, Manifest, ModuleOptions, OptionValue, Project, Release, ReleaseMode,
    SCHEMA_VERSION, ScalarValue, Source, validate_module_id, validate_option_key,
};

/// Repository-relative path to the declarative manifest.
pub use crate::domain::manifest::PATH;

/// A manifest loaded from disk, preserving the original document for round-trip.
pub struct LoadedManifest {
    pub manifest: Manifest,
    pub document: DocumentMut,
}

impl From<LoadedManifest> for crate::application::adoption::ManifestState {
    fn from(loaded: LoadedManifest) -> Self {
        Self {
            manifest: loaded.manifest,
            original: loaded.document.to_string(),
        }
    }
}

pub fn render_draft(draft: &crate::application::adoption::ManifestDraft) -> Result<String, Error> {
    use crate::application::adoption::ManifestDraft;
    match draft {
        ManifestDraft::Update {
            original,
            channel,
            version,
        } => {
            let mut doc: DocumentMut = original
                .parse()
                .map_err(|err| manifest_error(Path::new(PATH), err))?;
            set_source_channel(&mut doc, *channel);
            set_source_version(&mut doc, version.as_deref());
            Ok(doc.to_string())
        }
        ManifestDraft::Create(manifest) => {
            let mut doc = render_document(manifest);
            // Adoption writes explicit disabled modes even though the generic
            // manifest codec accepts omitted optional sections on input.
            if doc.get("release").is_none() {
                doc["release"]["mode"] = toml_edit::value("disabled");
            }
            if doc.get("publish").is_none() {
                doc["publish"]["enabled"] = toml_edit::value(false);
            }
            if doc.get("deploy").is_none() {
                doc["deploy"]["enabled"] = toml_edit::value(false);
            }
            Ok(doc.to_string())
        }
    }
}

impl Manifest {
    pub fn load(root: &Path) -> Result<Option<LoadedManifest>, Error> {
        let path = root.join(PATH);
        if !path.is_file() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path)?;
        let document = text
            .parse::<DocumentMut>()
            .map_err(|err| manifest_error(&path, err))?;
        let manifest = parse_document(&document).map_err(|reason| manifest_error(&path, reason))?;
        Ok(Some(LoadedManifest { manifest, document }))
    }

    pub fn save_new(root: &Path, manifest: &Manifest) -> Result<PathBuf, Error> {
        let path = root.join(PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let doc = render_document(manifest);
        fs::write(&path, doc.to_string())?;
        Ok(path)
    }
}

fn manifest_error(path: &Path, reason: impl fmt::Display) -> Error {
    Error::Config {
        path: path.display().to_string(),
        reason: reason.to_string(),
    }
}

fn parse_document(doc: &DocumentMut) -> Result<Manifest, String> {
    let schema_version = doc
        .get("schema-version")
        .and_then(Item::as_integer)
        .ok_or_else(|| "schema-version is required and must be an integer".to_string())?;
    if schema_version != SCHEMA_VERSION {
        return Err(format!(
            "schema-version must be {SCHEMA_VERSION}, got {schema_version}"
        ));
    }

    let modules = parse_modules(
        doc.get("modules")
            .ok_or_else(|| "modules is required".to_string())?,
    )?;

    let source = parse_source(
        doc.get("source")
            .and_then(Item::as_table_like)
            .ok_or_else(|| "[source] is required".to_string())?,
    )?;

    let project = parse_project(
        doc.get("project")
            .and_then(Item::as_table_like)
            .ok_or_else(|| "[project] is required".to_string())?,
    )?;

    let module_options = match doc.get("module-options") {
        None => Vec::new(),
        Some(item) => parse_module_options(item, &modules)?,
    };

    let release = match doc.get("release") {
        None => Release::default(),
        Some(item) => parse_release(item)?,
    };
    let publish = parse_capability(doc.get("publish"), "publish")?;
    let deploy = parse_capability(doc.get("deploy"), "deploy")?;

    Ok(Manifest {
        schema_version,
        modules,
        source,
        project,
        module_options,
        release,
        publish,
        deploy,
    })
}

fn parse_modules(item: &Item) -> Result<Vec<String>, String> {
    let array = item
        .as_array()
        .ok_or_else(|| "modules must be an array of module identifiers".to_string())?;
    if array.is_empty() {
        return Err("modules must be a non-empty array".to_string());
    }
    let mut seen = BTreeSet::new();
    let mut modules = Vec::new();
    for value in array.iter() {
        let id = value
            .as_str()
            .ok_or_else(|| "modules entries must be strings".to_string())?;
        validate_module_id(id)?;
        if !seen.insert(id.to_string()) {
            return Err(format!("duplicate module identifier '{id}'"));
        }
        modules.push(id.to_string());
    }
    Ok(modules)
}

fn parse_source(table: &dyn toml_edit::TableLike) -> Result<Source, String> {
    let channel = table
        .get("channel")
        .and_then(Item::as_str)
        .ok_or_else(|| "source.channel is required".to_string())?;
    let channel = Channel::parse(channel)?;
    let version = match table.get("version") {
        None => None,
        Some(item) => Some(
            item.as_str()
                .ok_or_else(|| "source.version must be a string".to_string())?
                .to_string(),
        ),
    };
    let source = Source { channel, version };
    crate::domain::manifest::validate_source(&source)?;
    Ok(source)
}

fn parse_project(table: &dyn toml_edit::TableLike) -> Result<Project, String> {
    let project_type = table
        .get("type")
        .and_then(Item::as_str)
        .ok_or_else(|| "project.type is required".to_string())?;
    if project_type.is_empty() {
        return Err("project.type must not be empty".to_string());
    }
    Ok(Project {
        project_type: project_type.to_string(),
    })
}

fn parse_module_options(item: &Item, modules: &[String]) -> Result<Vec<ModuleOptions>, String> {
    let table = item
        .as_table_like()
        .ok_or_else(|| "[module-options] must be a table".to_string())?;
    let mut result = Vec::new();
    for (name, value) in table.iter() {
        if !modules.iter().any(|m| m == name) {
            return Err(format!(
                "module-options contains '{name}' which is not in modules"
            ));
        }
        let options_table = value
            .as_table_like()
            .ok_or_else(|| format!("module-options.'{name}' must be a table"))?;
        let mut options = Vec::new();
        for (key, opt_value) in options_table.iter() {
            validate_option_key(key)?;
            options.push((key.to_string(), parse_option_value(opt_value)?));
        }
        result.push(ModuleOptions {
            module: name.to_string(),
            options,
        });
    }
    Ok(result)
}

fn parse_option_value(item: &Item) -> Result<OptionValue, String> {
    let Some(value) = item.as_value() else {
        return Err("module option values must not be nested tables".to_string());
    };
    parse_option_toml_value(value)
}

fn parse_option_toml_value(value: &Value) -> Result<OptionValue, String> {
    if let Some(v) = value.as_bool() {
        return Ok(OptionValue::Bool(v));
    }
    if let Some(v) = value.as_integer() {
        return Ok(OptionValue::Integer(v));
    }
    if let Some(v) = value.as_float() {
        return Ok(OptionValue::Float(v));
    }
    if let Some(v) = value.as_str() {
        return Ok(OptionValue::String(v.to_string()));
    }
    if let Some(array) = value.as_array() {
        let mut scalars = Vec::new();
        for entry in array.iter() {
            scalars.push(parse_scalar_value(entry)?);
        }
        return Ok(OptionValue::Array(scalars));
    }
    if value.is_datetime() {
        return Err(
            "module option date/time values are reserved for a later schema version".to_string(),
        );
    }
    Err("unsupported module option value type".to_string())
}

fn parse_scalar_value(value: &Value) -> Result<ScalarValue, String> {
    if let Some(v) = value.as_bool() {
        return Ok(ScalarValue::Bool(v));
    }
    if let Some(v) = value.as_integer() {
        return Ok(ScalarValue::Integer(v));
    }
    if let Some(v) = value.as_float() {
        return Ok(ScalarValue::Float(v));
    }
    if let Some(v) = value.as_str() {
        return Ok(ScalarValue::String(v.to_string()));
    }
    if value.is_datetime() {
        return Err(
            "module option date/time values are reserved for a later schema version".to_string(),
        );
    }
    Err("module option arrays may contain only scalar values".to_string())
}

fn parse_release(item: &Item) -> Result<Release, String> {
    let table = item
        .as_table_like()
        .ok_or_else(|| "[release] must be a table".to_string())?;
    let mode = match table.get("mode") {
        None => ReleaseMode::Disabled,
        Some(item) => ReleaseMode::parse(
            item.as_str()
                .ok_or_else(|| "release.mode must be a string".to_string())?,
        )?,
    };
    Ok(Release { mode })
}

fn parse_capability(item: Option<&Item>, name: &str) -> Result<Capability, String> {
    let Some(item) = item else {
        return Ok(Capability::default());
    };
    let table = item
        .as_table_like()
        .ok_or_else(|| format!("[{name}] must be a table"))?;
    let enabled = match table.get("enabled") {
        None => false,
        Some(item) => item
            .as_bool()
            .ok_or_else(|| format!("{name}.enabled must be a boolean"))?,
    };
    Ok(Capability { enabled })
}

/// Render a canonical manifest document (used for new manifests).
pub fn render_document(manifest: &Manifest) -> DocumentMut {
    let mut doc = DocumentMut::new();
    doc.insert("schema-version", toml_edit::value(manifest.schema_version));
    let mut modules = Array::new();
    for module in &manifest.modules {
        modules.push(module.as_str());
    }
    doc.insert("modules", Item::Value(Value::Array(modules)));

    let mut source = Table::new();
    source.insert(
        "channel",
        toml_edit::value(manifest.source.channel.as_str()),
    );
    if let Some(version) = &manifest.source.version {
        source.insert("version", toml_edit::value(version.as_str()));
    }
    doc.insert("source", Item::Table(source));

    let mut project = Table::new();
    project.insert(
        "type",
        toml_edit::value(manifest.project.project_type.as_str()),
    );
    doc.insert("project", Item::Table(project));

    if !manifest.module_options.is_empty() {
        let mut mo = Table::new();
        for entry in &manifest.module_options {
            let mut table = Table::new();
            for (key, value) in &entry.options {
                table.insert(key, Item::Value(option_value_to_toml(value)));
            }
            mo.insert(&entry.module, Item::Table(table));
        }
        doc.insert("module-options", Item::Table(mo));
    }

    if manifest.release.mode != ReleaseMode::Disabled {
        let mut release = Table::new();
        release.insert("mode", toml_edit::value(manifest.release.mode.as_str()));
        doc.insert("release", Item::Table(release));
    }
    if manifest.publish.enabled {
        let mut t = Table::new();
        t.insert("enabled", toml_edit::value(true));
        doc.insert("publish", Item::Table(t));
    }
    if manifest.deploy.enabled {
        let mut t = Table::new();
        t.insert("enabled", toml_edit::value(true));
        doc.insert("deploy", Item::Table(t));
    }

    doc
}

fn option_value_to_toml(value: &OptionValue) -> Value {
    match value {
        OptionValue::Bool(v) => Value::from(*v),
        OptionValue::String(v) => Value::from(v.as_str()),
        OptionValue::Integer(v) => Value::from(*v),
        OptionValue::Float(v) => Value::from(*v),
        OptionValue::Array(values) => {
            let mut arr = Array::new();
            for v in values {
                arr.push(scalar_to_toml(v));
            }
            Value::Array(arr)
        }
    }
}

fn scalar_to_toml(value: &ScalarValue) -> Value {
    match value {
        ScalarValue::Bool(v) => Value::from(*v),
        ScalarValue::String(v) => Value::from(v.as_str()),
        ScalarValue::Integer(v) => Value::from(*v),
        ScalarValue::Float(v) => Value::from(*v),
    }
}

/// Update the source version constraint in an existing manifest document.
pub fn set_source_version(doc: &mut DocumentMut, version: Option<&str>) {
    let Some(source) = doc.get_mut("source").and_then(Item::as_table_like_mut) else {
        return;
    };
    match version {
        Some(v) => {
            source.insert("version", toml_edit::value(v));
        }
        None => {
            source.remove("version");
        }
    }
}

/// Update source channel in an existing manifest document.
pub fn set_source_channel(doc: &mut DocumentMut, channel: Channel) {
    let Some(source) = doc.get_mut("source").and_then(Item::as_table_like_mut) else {
        return;
    };
    source.insert("channel", toml_edit::value(channel.as_str()));
}
