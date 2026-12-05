use crate::Error;
use crate::infrastructure::git::repository;

pub(in crate::commands::sync) fn current_target_repo() -> Option<String> {
    repository::current_origin_github_repo()
}

pub(in crate::commands::sync) fn parse_target_repo(repo: &str) -> Result<String, Error> {
    repository::parse_github_repo(repo).map_err(|value| Error::Repo { value })
}

#[cfg(test)]
mod tests {
    use super::parse_target_repo;
    use crate::infrastructure::git::repository::{github_slug_from_remote, is_owner_repo};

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
