use crate::Error;
use crate::commands::init::owners;
use crate::standard::adoption::{Adoption, CodeownersMode};

/// Folds every explicit flag onto the adoption. A flag wins over the record.
pub(crate) fn fold_common(
    adoption: &mut Adoption,
    request: &crate::standard::engine::CommonRequest,
) -> Result<(), Error> {
    if request.no_codeowners {
        adoption.codeowners = CodeownersMode::Skip;
    } else if !request.codeowners.is_empty() {
        owners::validate(&request.codeowners)?;
        adoption.codeowners = CodeownersMode::Owners(request.codeowners.clone());
    }

    match (request.policy, request.no_policy) {
        (true, false) => adoption.policy = true,
        (false, true) => adoption.policy = false,
        (false, false) => {}
        (true, true) => unreachable!("clap conflicts"),
    }
    match (request.status_comment, request.no_status_comment) {
        (true, false) => adoption.status_comment = true,
        (false, true) => adoption.status_comment = false,
        (false, false) => {}
        (true, true) => unreachable!("clap conflicts"),
    }
    if let Some(author) = &request.comment_author {
        adoption.comment_author = author.clone();
    }
    if let Some(token) = &request.comment_token {
        adoption.comment_token = token.clone();
    }
    match (request.release, request.no_release) {
        (true, false) => adoption.release = "release-please".to_string(),
        (false, true) => adoption.release = "none".to_string(),
        (false, false) => {}
        (true, true) => unreachable!("clap conflicts"),
    }
    match (request.deploy, request.no_deploy) {
        (true, false) => adoption.deploy = true,
        (false, true) => adoption.deploy = false,
        (false, false) => {}
        (true, true) => unreachable!("clap conflicts"),
    }
    match (request.conventions, request.no_conventions) {
        (true, false) => adoption.conventions = true,
        (false, true) => adoption.conventions = false,
        (false, false) => {}
        (true, true) => unreachable!("clap conflicts"),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::fold_common;
    use crate::cli::InitRequest;
    use crate::standard::adoption::{Adoption, CodeownersMode};
    use crate::standard::config::Config;
    use crate::standard::engine::CommonRequest;
    use crate::test_support::TempDir;

    fn request() -> InitRequest {
        InitRequest {
            path: std::path::PathBuf::from("."),
            non_interactive: true,
            interactive: false,
            codeowners: Vec::new(),
            no_codeowners: false,
            policy: false,
            no_policy: false,
            status_comment: false,
            no_status_comment: false,
            comment_author: None,
            comment_token: None,
            release: false,
            no_release: false,
            deploy: false,
            no_deploy: false,
            conventions: false,
            no_conventions: false,
            dry_run: false,
            force: false,
            clipboard: false,
            no_handoff: false,
        }
    }

    fn adoption_from(temp: &TempDir) -> (Config, Adoption) {
        let config = Config::load(temp.path()).expect("load");
        let adoption = Adoption::from_config(&config, "acme/standards");
        (config, adoption)
    }

    #[test]
    fn an_empty_record_yields_the_documented_defaults() {
        let temp = TempDir::new();
        let (_config, mut adoption) = adoption_from(&temp);
        fold_common(&mut adoption, &CommonRequest::from(&request())).expect("flags");

        assert!(adoption.policy, "the gate defaults on");
        assert!(!adoption.status_comment);
        assert!(adoption.conventions);
        assert_eq!(adoption.codeowners, CodeownersMode::Keep);
        assert_eq!(adoption.release, "none");
        assert!(!adoption.deploy);
    }

    #[test]
    fn an_existing_record_supplies_the_defaults() {
        let temp = TempDir::new();
        fs::write(
            temp.path().join(".alu.standards.toml"),
            "version = \"v0.5.0\"\n\n[policy]\nenabled = false\nstatus_comment = true\ncomment_author = \"Previous\"\ncomment_token = \"PREVIOUS\"\n\n[release]\ntool = \"release-please\"\n\n[deploy]\nenabled = true\n\n[codeowners]\nmode = \"owners\"\nowners = [\"@acme/core\"]\n",
        )
        .expect("write");

        let (_config, mut adoption) = adoption_from(&temp);
        fold_common(&mut adoption, &CommonRequest::from(&request())).expect("flags");

        assert!(!adoption.policy, "a previous decision must survive");
        assert!(adoption.status_comment);
        assert_eq!(adoption.comment_author, "Previous");
        assert_eq!(adoption.release, "release-please");
        assert!(adoption.deploy);
        assert_eq!(
            adoption.codeowners,
            CodeownersMode::Owners(vec!["@acme/core".to_string()])
        );
    }

    #[test]
    fn flags_override_the_record() {
        let temp = TempDir::new();
        let (_config, mut adoption) = adoption_from(&temp);
        let mut request = request();
        request.codeowners = vec!["@acme/core".to_string(), "@acme/bots".to_string()];
        request.no_policy = true;
        request.status_comment = true;
        request.release = true;
        request.deploy = true;
        request.no_conventions = true;
        request.comment_author = Some("Bot".to_string());

        fold_common(&mut adoption, &CommonRequest::from(&request)).expect("flags");

        assert_eq!(
            adoption.codeowners,
            CodeownersMode::Owners(vec!["@acme/core".to_string(), "@acme/bots".to_string()])
        );
        assert!(!adoption.policy);
        assert!(adoption.status_comment);
        assert_eq!(adoption.comment_author, "Bot");
        assert_eq!(adoption.release, "release-please");
        assert!(adoption.deploy);
        assert!(!adoption.conventions);
    }

    #[test]
    fn an_owner_without_a_handle_is_rejected() {
        let temp = TempDir::new();
        let (_config, mut adoption) = adoption_from(&temp);
        let mut request = request();
        request.codeowners = vec!["acme/core".to_string()];

        let err = fold_common(&mut adoption, &CommonRequest::from(&request))
            .expect_err("must be rejected");
        assert!(err.to_string().contains("acme/core"), "{err}");
    }

    #[test]
    fn absence_preserves_existing_record() {
        let temp = TempDir::new();
        fs::write(
            temp.path().join(".alu.standards.toml"),
            "version = \"v0.5.0\"\n\n[policy]\nenabled = true\nstatus_comment = false\n\n[release]\ntool = \"release-please\"\n\n[deploy]\nenabled = true\n\n[conventions]\norganization = true\n",
        )
        .expect("write");
        let (_config, mut adoption) = adoption_from(&temp);
        // all flags absent
        fold_common(&mut adoption, &CommonRequest::from(&request())).expect("flags");
        assert!(adoption.policy);
        assert!(!adoption.status_comment);
        assert_eq!(adoption.release, "release-please");
        assert!(adoption.deploy);
        assert!(adoption.conventions);
    }

    #[test]
    fn negative_flag_sets_false_same_as_no_answer() {
        let temp = TempDir::new();
        let (_config, mut adoption) = adoption_from(&temp);
        let mut req = request();
        req.no_deploy = true;
        fold_common(&mut adoption, &CommonRequest::from(&req)).expect("flags");
        assert!(!adoption.deploy);
    }

    #[test]
    fn explicit_positive_overrides_record() {
        let temp = TempDir::new();
        fs::write(
            temp.path().join(".alu.standards.toml"),
            "version = \"v0.5.0\"\n\n[policy]\nenabled = false\n",
        )
        .expect("write");
        let (_config, mut adoption) = adoption_from(&temp);
        let mut req = request();
        req.policy = true;
        fold_common(&mut adoption, &CommonRequest::from(&req)).expect("flags");
        assert!(adoption.policy);
    }
}
