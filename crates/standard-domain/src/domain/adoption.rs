//! Pure adoption model (decisions, plan, report).

pub const DEFAULT_COMMENT_AUTHOR: &str = "AiluraKitty";
pub const DEFAULT_COMMENT_TOKEN: &str = "AILURA_PR_COMPLIANCE_TOKEN";
pub const DEFAULT_REPO: &str = "ailuracollective/standards";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision<T> {
    Absent,
    Set(T),
}

impl<T> Decision<T> {
    pub fn or(self, default: T) -> T {
        match self {
            Self::Absent => default,
            Self::Set(value) => value,
        }
    }

    pub fn is_set(&self) -> bool {
        matches!(self, Self::Set(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeownersDecision {
    Keep,
    Skip,
    Owners(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionInput {
    pub codeowners: Decision<CodeownersDecision>,
    pub policy: Decision<bool>,
    pub status_comment: Decision<bool>,
    pub comment_author: Decision<String>,
    pub comment_token: Decision<String>,
    pub release: Decision<String>,
    pub deploy: Decision<bool>,
    pub conventions: Decision<bool>,
}

/// Canonical desired adoption state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionManifest {
    pub version: String,
    pub repo: String,
    pub codeowners: CodeownersDecision,
    pub policy: bool,
    pub status_comment: bool,
    pub comment_author: String,
    pub comment_token: String,
    pub release: String,
    pub deploy: bool,
    pub conventions: bool,
}

impl AdoptionManifest {
    pub fn defaults(repo: impl Into<String>) -> Self {
        Self {
            version: String::new(),
            repo: repo.into(),
            codeowners: CodeownersDecision::Keep,
            policy: true,
            status_comment: false,
            comment_author: DEFAULT_COMMENT_AUTHOR.to_string(),
            comment_token: DEFAULT_COMMENT_TOKEN.to_string(),
            release: "none".to_string(),
            deploy: false,
            conventions: true,
        }
    }

    pub fn apply(&mut self, input: AdoptionInput) {
        if let Decision::Set(v) = input.codeowners {
            self.codeowners = v;
        }
        if let Decision::Set(v) = input.policy {
            self.policy = v;
        }
        if let Decision::Set(v) = input.status_comment {
            self.status_comment = v;
        }
        if let Decision::Set(v) = input.comment_author {
            self.comment_author = v;
        }
        if let Decision::Set(v) = input.comment_token {
            self.comment_token = v;
        }
        if let Decision::Set(v) = input.release {
            self.release = v;
        }
        if let Decision::Set(v) = input.deploy {
            self.deploy = v;
        }
        if let Decision::Set(v) = input.conventions {
            self.conventions = v;
        }
    }

    pub fn uses_release_please(&self) -> bool {
        self.release == "release-please"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionPlan {
    pub manifest: AdoptionManifest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionReport {
    pub applied: bool,
    pub warnings: Vec<String>,
}

/// Precedence for repository source: flag, then record, then canonical.
pub fn resolve_repo(flag: Option<&str>, recorded: Option<&str>) -> String {
    flag.map(str::to_string)
        .or_else(|| recorded.map(str::to_string))
        .unwrap_or_else(|| DEFAULT_REPO.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_legacy_contract() {
        let m = AdoptionManifest::defaults("acme/standards");
        assert!(m.policy);
        assert!(!m.status_comment);
        assert!(m.conventions);
        assert_eq!(m.codeowners, CodeownersDecision::Keep);
        assert_eq!(m.release, "none");
        assert!(!m.deploy);
        assert_eq!(m.comment_author, DEFAULT_COMMENT_AUTHOR);
        assert_eq!(m.comment_token, DEFAULT_COMMENT_TOKEN);
    }

    #[test]
    fn repo_precedence_flag_then_record_then_canonical() {
        assert_eq!(resolve_repo(None, None), DEFAULT_REPO);
        assert_eq!(resolve_repo(None, Some("acme/recorded")), "acme/recorded");
        assert_eq!(
            resolve_repo(Some("acme/flag"), Some("acme/recorded")),
            "acme/flag"
        );
    }

    #[test]
    fn apply_only_sets_present_decisions() {
        let mut m = AdoptionManifest::defaults("acme/standards");
        m.apply(AdoptionInput {
            codeowners: Decision::Set(CodeownersDecision::Skip),
            policy: Decision::Absent,
            status_comment: Decision::Set(true),
            comment_author: Decision::Absent,
            comment_token: Decision::Absent,
            release: Decision::Set("release-please".into()),
            deploy: Decision::Absent,
            conventions: Decision::Set(false),
        });
        assert_eq!(m.codeowners, CodeownersDecision::Skip);
        assert!(m.policy); // preserved
        assert!(m.status_comment);
        assert_eq!(m.release, "release-please");
        assert!(!m.conventions);
    }

    #[test]
    fn preserves_all_adoption_options_in_canonical_manifest() {
        let mut m = AdoptionManifest::defaults("acme/standards");
        m.version = "v1.2.3".into();
        m.apply(AdoptionInput {
            codeowners: Decision::Set(CodeownersDecision::Owners(vec!["@acme/core".into()])),
            policy: Decision::Set(false),
            status_comment: Decision::Set(true),
            comment_author: Decision::Set("AcmeBot".into()),
            comment_token: Decision::Set("ACME_TOKEN".into()),
            release: Decision::Set("release-please".into()),
            deploy: Decision::Set(true),
            conventions: Decision::Set(false),
        });
        assert_eq!(m.version, "v1.2.3");
        assert_eq!(m.repo, "acme/standards");
        assert_eq!(
            m.codeowners,
            CodeownersDecision::Owners(vec!["@acme/core".into()])
        );
        assert!(!m.policy);
        assert!(m.status_comment);
        assert_eq!(m.comment_author, "AcmeBot");
        assert_eq!(m.comment_token, "ACME_TOKEN");
        assert_eq!(m.release, "release-please");
        assert!(m.deploy);
        assert!(!m.conventions);
        assert!(m.uses_release_please());
    }
}
