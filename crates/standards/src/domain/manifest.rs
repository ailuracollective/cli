//! Pure manifest model and validation.

use std::fmt;

use crate::domain::version_policy as version;

pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub schema_version: i64,
    pub modules: Vec<String>,
    pub source: Source,
    pub project: Project,
    pub module_options: Vec<ModuleOptions>,
    pub release: Release,
    pub publish: Capability,
    pub deploy: Capability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub channel: Channel,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Release,
    Rolling,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Rolling => "rolling",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "release" => Ok(Self::Release),
            "rolling" => Ok(Self::Rolling),
            other => Err(format!(
                "source.channel must be \"release\" or \"rolling\", got \"{other}\""
            )),
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub project_type: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModuleOptions {
    pub module: String,
    pub options: Vec<(String, OptionValue)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OptionValue {
    Bool(bool),
    String(String),
    Integer(i64),
    Float(f64),
    Array(Vec<ScalarValue>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScalarValue {
    Bool(bool),
    String(String),
    Integer(i64),
    Float(f64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub mode: ReleaseMode,
}

impl Default for Release {
    fn default() -> Self {
        Self {
            mode: ReleaseMode::Disabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReleaseMode {
    #[default]
    Disabled,
    Grouped,
    Independent,
}

impl ReleaseMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Grouped => "grouped",
            Self::Independent => "independent",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "disabled" => Ok(Self::Disabled),
            "grouped" => Ok(Self::Grouped),
            "independent" => Ok(Self::Independent),
            other => Err(format!(
                "release.mode must be \"disabled\", \"grouped\", or \"independent\", got \"{other}\""
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capability {
    pub enabled: bool,
}

impl Manifest {
    pub fn is_rolling(&self) -> bool {
        self.source.channel == Channel::Rolling
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "schema-version must be {SCHEMA_VERSION}, got {}",
                self.schema_version
            ));
        }
        validate_modules(&self.modules)?;
        validate_source(&self.source)?;
        if self.project.project_type.is_empty() {
            return Err("project.type must not be empty".to_string());
        }
        for entry in &self.module_options {
            if !self.modules.iter().any(|m| m == &entry.module) {
                return Err(format!(
                    "module-options contains '{}' which is not in modules",
                    entry.module
                ));
            }
            for (key, _) in &entry.options {
                validate_option_key(key)?;
            }
        }
        Ok(())
    }
}

pub fn validate_module_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("module identifier must not be empty".to_string());
    }
    let ok = id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        && id.split(['.', '-']).all(|segment| !segment.is_empty());
    if !ok {
        return Err(format!(
            "invalid module identifier '{id}': expected lowercase ASCII alphanumeric segments separated by '.' or '-'"
        ));
    }
    Ok(())
}

pub fn validate_modules(modules: &[String]) -> Result<(), String> {
    if modules.is_empty() {
        return Err("modules must be a non-empty array".to_string());
    }
    let mut seen = std::collections::BTreeSet::new();
    for id in modules {
        validate_module_id(id)?;
        if !seen.insert(id.clone()) {
            return Err(format!("duplicate module identifier '{id}'"));
        }
    }
    Ok(())
}

pub fn validate_source(source: &Source) -> Result<(), String> {
    match source.channel {
        Channel::Release => {
            let Some(ref v) = source.version else {
                return Err(
                    "source.version is required when source.channel is \"release\"".to_string(),
                );
            };
            version::VersionSelector::parse(v)?;
        }
        Channel::Rolling => {
            if source.version.is_some() {
                return Err(
                    "source.version is forbidden when source.channel is \"rolling\"".to_string(),
                );
            }
        }
    }
    Ok(())
}

pub fn validate_option_key(key: &str) -> Result<(), String> {
    let ok = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && key.split('-').all(|s| !s.is_empty());
    if !ok {
        return Err(format!(
            "invalid module option key '{key}': expected lowercase kebab-case"
        ));
    }
    Ok(())
}

/// Repository-relative path to the declarative adoption manifest.
pub const PATH: &str = ".ailura/standards/manifest.toml";
