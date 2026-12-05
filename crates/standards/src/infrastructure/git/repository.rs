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

pub use crate::domain::source::{github_slug_from_remote, is_owner_repo, parse_github_repo};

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
