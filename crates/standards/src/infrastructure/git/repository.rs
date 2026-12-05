use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRepoSlug(pub String);

pub trait CommandRunner {
    fn run(&self, program: &str, args: &[&str]) -> std::io::Result<std::process::Output>;
}

pub struct ProcessRunner;

impl CommandRunner for ProcessRunner {
    fn run(&self, program: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
        Command::new(program).args(args).output()
    }
}

pub fn current_origin_github_repo() -> Option<String> {
    current_origin_github_repo_with(&ProcessRunner)
}

pub fn current_origin_github_repo_with(runner: &impl CommandRunner) -> Option<String> {
    let output = runner.run("git", &["remote", "get-url", "origin"]).ok()?;
    if !output.status.success() {
        return None;
    }
    let remote = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if remote.is_empty() {
        return None;
    }
    github_slug_from_remote(&remote).ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_github_remotes() {
        for remote in [
            "git@github.com:ailuracollective/standards.git",
            "https://github.com/ailuracollective/standards.git",
            "ssh://git@github.com/ailuracollective/standards.git",
            "https://github.com/ailuracollective/standards",
        ] {
            assert_eq!(
                github_slug_from_remote(remote).unwrap(),
                "ailuracollective/standards"
            );
        }
    }

    #[test]
    fn rejects_non_github_remote() {
        assert!(github_slug_from_remote("git@gitlab.com:org/repo.git").is_err());
    }
}
