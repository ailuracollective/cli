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

pub(crate) fn is_commit(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn parse_github_repo(repo: &str) -> Result<String, String> {
    github_slug_from_remote(repo).or_else(|_| {
        let trimmed = repo.trim();
        if is_owner_repo(trimmed) {
            Ok(trimmed.to_string())
        } else {
            Err(repo.to_string())
        }
    })
}

pub fn github_slug_from_remote(remote: &str) -> Result<String, String> {
    let remote = remote.trim();
    let path = if let Some(path) = remote
        .strip_prefix("https://github.com/")
        .or_else(|| remote.strip_prefix("http://github.com/"))
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))
    {
        path
    } else if let Some(path) = remote.strip_prefix("git@github.com:") {
        path
    } else {
        return Err(remote.to_string());
    };

    let slug = path.trim_end_matches('/').trim_end_matches(".git");
    if is_owner_repo(slug) {
        Ok(slug.to_string())
    } else {
        Err(remote.to_string())
    }
}

pub fn is_owner_repo(value: &str) -> bool {
    let mut parts = value.split('/');
    let Some(owner) = parts.next() else {
        return false;
    };
    let Some(repo) = parts.next() else {
        return false;
    };
    !owner.is_empty() && !repo.is_empty() && parts.next().is_none()
}
