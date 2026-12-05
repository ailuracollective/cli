use super::legacy_config::Config;
use crate::Error;
use crate::domain::adoption::{
    AdoptionManifest as Adoption, CodeownersDecision as CodeownersMode, DEFAULT_COMMENT_AUTHOR,
    DEFAULT_COMMENT_TOKEN,
};
impl CodeownersMode {
    fn from_record(config: &Config) -> Self {
        match config.text(Some("codeowners"), "mode") {
            Some("skip") => Self::Skip,
            Some("owners") => Self::Owners(config.strings("codeowners", "owners")),
            _ => Self::Keep,
        }
    }

    fn write(&self, config: &mut Config) {
        match self {
            Self::Keep => {
                config.set_in("codeowners", "mode", "keep");
                config.remove_in("codeowners", "owners");
            }
            Self::Skip => {
                config.set_in("codeowners", "mode", "skip");
                config.remove_in("codeowners", "owners");
            }
            Self::Owners(owners) => {
                config.set_in("codeowners", "mode", "owners");
                config.set_strings("codeowners", "owners", owners);
            }
        }
    }
}

impl Adoption {
    /// The record supplies every answer; an absent record yields the documented
    /// defaults, which is what makes re-running `init` non-destructive.
    pub fn from_config(config: &Config, repo: &str) -> Self {
        Self {
            version: config.text(None, "version").unwrap_or_default().to_string(),
            repo: repo.to_string(),
            codeowners: CodeownersMode::from_record(config),
            policy: config.boolean("policy", "enabled").unwrap_or(true),
            status_comment: config.boolean("policy", "status_comment").unwrap_or(false),
            comment_author: config
                .text(Some("policy"), "comment_author")
                .unwrap_or(DEFAULT_COMMENT_AUTHOR)
                .to_string(),
            comment_token: config
                .text(Some("policy"), "comment_token")
                .unwrap_or(DEFAULT_COMMENT_TOKEN)
                .to_string(),
            release: config
                .text(Some("release"), "tool")
                .unwrap_or("none")
                .to_string(),
            deploy: config.boolean("deploy", "enabled").unwrap_or(false),
            conventions: config
                .boolean("conventions", "organization")
                .unwrap_or(true),
        }
    }

    /// Writes the adoption into the record, then saves it.
    pub fn store(&self, config: &mut Config) -> Result<(), Error> {
        config.set("version", &self.version);
        config.set("repo", &self.repo);
        config.set_bool("policy", "enabled", self.policy);
        config.set_bool("policy", "status_comment", self.status_comment);
        if self.status_comment {
            config.set_in("policy", "comment_author", &self.comment_author);
            config.set_in("policy", "comment_token", &self.comment_token);
        }
        self.codeowners.write(config);
        config.set_in("release", "tool", &self.release);
        config.set_bool("deploy", "enabled", self.deploy);
        config.set_bool("conventions", "organization", self.conventions);
        config.save()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::migration::legacy_config::Config;
    use std::fs;

    fn temp(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("ailura-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("mkdir");
        p
    }

    #[test]
    fn full_adoption_mapping_preserves_every_option() {
        let dir = temp("adoption-map");
        let mut config = Config::load(&dir).expect("load");
        let mut adoption = Adoption::from_config(&config, "acme/standards");
        adoption.version = "v2.0.0".to_string();
        adoption.codeowners = CodeownersMode::Owners(vec!["@acme/core".into(), "@acme/ops".into()]);
        adoption.policy = false;
        adoption.status_comment = true;
        adoption.comment_author = "AcmeBot".to_string();
        adoption.comment_token = "ACME_TOKEN".to_string();
        adoption.release = "release-please".to_string();
        adoption.deploy = true;
        adoption.conventions = false;
        adoption.store(&mut config).expect("store");

        let reloaded = Config::load(&dir).expect("reload");
        let got = Adoption::from_config(&reloaded, "acme/standards");
        assert_eq!(got, adoption);
        let domain = got;
        assert_eq!(domain.version, "v2.0.0");
        assert_eq!(domain.repo, "acme/standards");
        assert_eq!(
            domain.codeowners,
            crate::domain::adoption::CodeownersDecision::Owners(vec![
                "@acme/core".into(),
                "@acme/ops".into()
            ])
        );
        assert!(!domain.policy);
        assert!(domain.status_comment);
        assert_eq!(domain.comment_author, "AcmeBot");
        assert_eq!(domain.comment_token, "ACME_TOKEN");
        assert_eq!(domain.release, "release-please");
        assert!(domain.deploy);
        assert!(!domain.conventions);
        assert_eq!(domain, adoption);
        let _ = fs::remove_dir_all(&dir);
    }
}
