//! Pure source identity model.

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryId {
    owner: String,
    name: String,
}

#[allow(dead_code)]
impl RepositoryId {
    pub fn parse(value: &str) -> Result<Self, String> {
        let (owner, name) = value
            .split_once('/')
            .ok_or_else(|| format!("invalid repository '{value}': expected owner/name"))?;
        if owner.is_empty() || name.is_empty() || name.contains('/') {
            return Err(format!("invalid repository '{value}': expected owner/name"));
        }
        Ok(Self {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn as_str(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSelector {
    LatestRelease,
    Branch,
    Rev(String),
}

/// Which version of a remote resource to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    LatestRelease,
    Branch,
    Rev(String),
}

impl Source {
    pub fn is_mutable(&self) -> bool {
        matches!(self, Self::Branch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSource {
    pub repository: RepositoryId,
    pub requested: SourceSelector,
    pub reference: String,
    pub commit: String,
    pub resolved_release: Option<String>,
}
