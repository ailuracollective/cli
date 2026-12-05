use crate::Error;
use crate::RunContext;
use crate::application::engine::{self, Mode};
use crate::cli::{InitRequest, Standards};
use crate::commands::shared::adoption;

pub(crate) mod ext;
pub(crate) mod input;

/// Adopts the standard here: asks, installs, and records.
pub fn run(
    group: &Standards,
    request: &InitRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let common = engine::CommonRequest {
        path: request.path.clone(),
        non_interactive: request.non_interactive,
        interactive: request.interactive,
        codeowners: request.codeowners.clone(),
        no_codeowners: request.no_codeowners,
        policy: request.policy,
        no_policy: request.no_policy,
        status_comment: request.status_comment,
        no_status_comment: request.no_status_comment,
        comment_author: request.comment_author.clone(),
        comment_token: request.comment_token.clone(),
        release: request.release,
        no_release: request.no_release,
        deploy: request.deploy,
        no_deploy: request.no_deploy,
        conventions: request.conventions,
        no_conventions: request.no_conventions,
        dry_run: request.dry_run,
        force: request.force,
        clipboard: request.clipboard,
        no_handoff: request.no_handoff,
    };
    adoption::run_adoption(&group.scope, Mode::Init, "init", &common, ctx)
}
