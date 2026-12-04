use std::process::Command;

use crate::Error;
use crate::cli::SyncTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::commands::sync) struct TargetRepo {
    pub(in crate::commands::sync) repo: String,
    pub(in crate::commands::sync) load_local: bool,
}

impl TargetRepo {
    pub(in crate::commands::sync) fn current(repo: String) -> Self {
        Self {
            repo,
            load_local: true,
        }
    }

    pub(in crate::commands::sync) fn named(repo: String) -> Self {
        Self {
            repo,
            load_local: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::commands::sync) enum TargetDecision {
    Use(TargetRepo),
    Ask,
}

pub(in crate::commands::sync) fn target_decision(
    named: Option<String>,
    choice: Option<SyncTarget>,
    current: Option<String>,
    interactive: bool,
) -> Result<TargetDecision, Error> {
    let Some(named) = named else {
        return current
            .map(|repo| TargetDecision::Use(TargetRepo::current(repo)))
            .ok_or(Error::NoTargetRepo);
    };

    let Some(current) = current else {
        return match choice {
            Some(SyncTarget::Current) => Err(Error::NoTargetRepo),
            _ => Ok(TargetDecision::Use(TargetRepo::named(named))),
        };
    };

    if named.eq_ignore_ascii_case(&current) {
        return Ok(TargetDecision::Use(match choice {
            Some(SyncTarget::Named) => TargetRepo::named(named),
            _ => TargetRepo::current(current),
        }));
    }

    match choice {
        Some(SyncTarget::Current) => Ok(TargetDecision::Use(TargetRepo::current(current))),
        Some(SyncTarget::Named) => Ok(TargetDecision::Use(TargetRepo::named(named))),
        None if interactive => Ok(TargetDecision::Ask),
        None => Err(Error::TargetMismatch { named, current }),
    }
}

pub(in crate::commands::sync) fn current_target_repo() -> Option<String> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let remote = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if remote.is_empty() {
        return None;
    }
    github_slug_from_remote(&remote).ok()
}

pub(in crate::commands::sync) fn parse_target_repo(repo: &str) -> Result<String, Error> {
    github_slug_from_remote(repo).or_else(|_| {
        let trimmed = repo.trim();
        if is_owner_repo(trimmed) {
            Ok(trimmed.to_string())
        } else {
            Err(Error::Repo {
                value: repo.to_string(),
            })
        }
    })
}

fn github_slug_from_remote(remote: &str) -> Result<String, Error> {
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
        return Err(Error::Repo {
            value: remote.to_string(),
        });
    };

    let slug = path.trim_end_matches('/').trim_end_matches(".git");
    if is_owner_repo(slug) {
        Ok(slug.to_string())
    } else {
        Err(Error::Repo {
            value: remote.to_string(),
        })
    }
}

fn is_owner_repo(value: &str) -> bool {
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
    use super::{
        TargetDecision, TargetRepo, github_slug_from_remote, is_owner_repo, parse_target_repo,
        target_decision,
    };
    use crate::cli::SyncTarget;

    #[test]
    fn an_ambiguous_named_target_errors_non_interactively() {
        let err = target_decision(
            Some("acme/named".to_string()),
            None,
            Some("acme/current".to_string()),
            false,
        )
        .expect_err("mismatch must fail");
        assert!(err.to_string().contains("--target current|named"));
    }

    #[test]
    fn target_flags_resolve_mismatch_and_control_local_config() {
        let named = Some("acme/named".to_string());
        let current = Some("acme/current".to_string());
        assert_eq!(
            target_decision(named.clone(), None, current.clone(), true).expect("interactive asks"),
            TargetDecision::Ask
        );
        assert_eq!(
            target_decision(
                named.clone(),
                Some(SyncTarget::Current),
                current.clone(),
                false
            )
            .expect("current is explicit"),
            TargetDecision::Use(TargetRepo::current("acme/current".to_string()))
        );
        assert_eq!(
            target_decision(named, Some(SyncTarget::Named), current, false)
                .expect("named is explicit"),
            TargetDecision::Use(TargetRepo::named("acme/named".to_string()))
        );
    }

    #[test]
    fn an_explicit_remote_without_a_current_repository_omits_local_config() {
        assert_eq!(
            target_decision(Some("acme/named".to_string()), None, None, false)
                .expect("named remote needs no current repository"),
            TargetDecision::Use(TargetRepo::named("acme/named".to_string()))
        );
    }

    #[test]
    fn parses_github_slug_from_common_remote_urls() {
        for remote in [
            "git@github.com:ailuracollective/standards.git",
            "https://github.com/ailuracollective/standards.git",
            "ssh://git@github.com/ailuracollective/standards.git",
            "https://github.com/ailuracollective/standards",
        ] {
            assert_eq!(
                github_slug_from_remote(remote).expect("slug"),
                "ailuracollective/standards",
                "{remote}"
            );
        }
    }

    #[test]
    fn rejects_non_github_or_invalid_remotes() {
        assert!(github_slug_from_remote("git@gitlab.com:org/repo.git").is_err());
        assert!(github_slug_from_remote("https://github.com/org").is_err());
    }

    #[test]
    fn accepts_owner_repo_format() {
        assert!(is_owner_repo("ailuracollective/standards"));
        assert!(!is_owner_repo("ailuracollective"));
        assert!(!is_owner_repo("a/b/c"));
    }

    #[test]
    fn resolves_explicit_target_repo() {
        assert_eq!(
            parse_target_repo("ailuracollective/standards").expect("repo"),
            "ailuracollective/standards"
        );
        assert_eq!(
            parse_target_repo("https://github.com/ailuracollective/standards.git").expect("repo"),
            "ailuracollective/standards"
        );
    }
}
