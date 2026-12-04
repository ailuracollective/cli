use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::commands::shared::scope::ScopeArgs;
use crate::standard::engine::{self, InitFlow, Mode};

fn to_domain(e: crate::Error) -> ailura_standard::Error {
    match e {
        crate::Error::Repo { value } => ailura_standard::Error::Repo { value },
        crate::Error::NoRelease { repo } => ailura_standard::Error::NoRelease { repo },
        crate::Error::NoSuchVersion { repo, reference } => {
            ailura_standard::Error::NoSuchVersion { repo, reference }
        }
        crate::Error::NoVersionNumber {
            requested,
            available,
        } => ailura_standard::Error::NoVersionNumber {
            requested,
            available,
        },
        crate::Error::NoConfigHome => ailura_standard::Error::NoConfigHome,
        crate::Error::Config { path, reason } => ailura_standard::Error::Config { path, reason },
        crate::Error::LabelManifest { reason } => ailura_standard::Error::LabelManifest { reason },
        crate::Error::LabelLocal { reason } => ailura_standard::Error::LabelLocal { reason },
        crate::Error::LabelList { repo, reason } => {
            ailura_standard::Error::LabelList { repo, reason }
        }
        crate::Error::LabelOperationsFailed { count } => {
            ailura_standard::Error::LabelOperationsFailed { count }
        }
        crate::Error::DeletionThresholdExceeded {
            planned,
            limit,
            remote,
        } => ailura_standard::Error::DeletionThresholdExceeded {
            planned,
            limit,
            remote,
        },
        crate::Error::DeleteConfirmationRequired => {
            ailura_standard::Error::DeleteConfirmationRequired
        }
        crate::Error::TargetMismatch { named, current } => {
            ailura_standard::Error::TargetMismatch { named, current }
        }
        crate::Error::NoTargetRepo => ailura_standard::Error::NoTargetRepo,
        crate::Error::NoTerminal => ailura_standard::Error::NoTerminal,
        crate::Error::Prompt(s) => ailura_standard::Error::Prompt(s),
        crate::Error::Owners { owner } => ailura_standard::Error::Owners { owner },
        crate::Error::PolicyShape { keys } => ailura_standard::Error::PolicyShape { keys },
        crate::Error::Conflicts { count } => ailura_standard::Error::Conflicts { count },
        crate::Error::Remote(msg) => ailura_standard::Error::Remote(msg),
        crate::Error::NotFound { path } => ailura_standard::Error::NotFound { path },
        crate::Error::NotText { path } => ailura_standard::Error::NotText { path },
        crate::Error::Io(e) => ailura_standard::Error::Io(e),
    }
}

impl From<&crate::cli::InitRequest> for engine::CommonRequest {
    fn from(r: &crate::cli::InitRequest) -> Self {
        Self {
            path: r.path.clone(),
            non_interactive: r.non_interactive,
            interactive: r.interactive,
            codeowners: r.codeowners.clone(),
            no_codeowners: r.no_codeowners,
            policy: r.policy,
            no_policy: r.no_policy,
            status_comment: r.status_comment,
            no_status_comment: r.no_status_comment,
            comment_author: r.comment_author.clone(),
            comment_token: r.comment_token.clone(),
            release: r.release,
            no_release: r.no_release,
            deploy: r.deploy,
            no_deploy: r.no_deploy,
            conventions: r.conventions,
            no_conventions: r.no_conventions,
            dry_run: r.dry_run,
            force: r.force,
            clipboard: r.clipboard,
            no_handoff: r.no_handoff,
        }
    }
}

impl From<&crate::cli::UpdateRequest> for engine::CommonRequest {
    fn from(r: &crate::cli::UpdateRequest) -> Self {
        Self {
            path: r.path.clone(),
            non_interactive: r.non_interactive,
            interactive: r.interactive,
            codeowners: r.codeowners.clone(),
            no_codeowners: r.no_codeowners,
            policy: r.policy,
            no_policy: r.no_policy,
            status_comment: r.status_comment,
            no_status_comment: r.no_status_comment,
            comment_author: r.comment_author.clone(),
            comment_token: r.comment_token.clone(),
            release: r.release,
            no_release: r.no_release,
            deploy: r.deploy,
            no_deploy: r.no_deploy,
            conventions: r.conventions,
            no_conventions: r.no_conventions,
            dry_run: r.dry_run,
            force: r.force,
            clipboard: r.clipboard,
            no_handoff: r.no_handoff,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AdoptionOutput {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub changed: bool,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

struct CliInitFlow;

impl InitFlow for CliInitFlow {
    fn fold(
        &self,
        adoption: &mut crate::standard::adoption::Adoption,
        request: &engine::CommonRequest,
    ) -> Result<(), ailura_standard::Error> {
        crate::commands::init::input::flags::fold_common(adoption, request).map_err(to_domain)
    }

    fn ask(
        &self,
        adoption: &mut crate::standard::adoption::Adoption,
        request: &engine::CommonRequest,
        prompt_for_ref: bool,
    ) -> Result<(), ailura_standard::Error> {
        crate::commands::init::ext::prompt::ask_common(adoption, request, prompt_for_ref)
            .map_err(to_domain)
    }

    fn confirm_overwrite(
        &self,
        plan: &crate::standard::materialize::Plan,
        stderr: &mut dyn std::io::Write,
    ) -> Result<bool, ailura_standard::Error> {
        crate::commands::init::ext::prompt::confirm_overwrite(plan, stderr).map_err(to_domain)
    }

    fn handoff(
        &self,
        snapshot: &ailura_versioning::snapshot::Snapshot,
        request: &engine::CommonRequest,
        ctx: &mut RunContext<'_>,
    ) -> Result<(), ailura_standard::Error> {
        crate::commands::init::ext::handoff::emit_common(snapshot, request, ctx).map_err(to_domain)
    }
}

pub(crate) fn run_adoption(
    scope: &ScopeArgs,
    mode: Mode,
    command: &'static str,
    common: &engine::CommonRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let result = engine::run(scope, mode, common, &CliInitFlow, ctx)?;
    let out = AdoptionOutput {
        command,
        path: common.path.display().to_string(),
        dry_run: common.dry_run,
        changed: result.materialize.created + result.materialize.updated > 0,
        conflicts: result.materialize.conflicts.clone(),
        warnings: result.warnings.clone(),
    };
    if ctx.format == ailura_core::OutputFormat::Json {
        ailura_core::output::write_json_line(ctx.stdout, &out)
            .map_err(|e| Error::Remote(e.to_string()))?;
    } else {
        let message = match (command, out.dry_run) {
            ("init", true) => format!("dry-run: init plan evaluated for {}", out.path),
            ("init", false) => format!("initialized standards in {}", out.path),
            ("update", true) => format!("dry-run: update plan evaluated for {}", out.path),
            ("update", false) => format!("updated standards in {}", out.path),
            (_, true) => format!("dry-run: {command} plan evaluated for {}", out.path),
            (_, false) => format!("{command} completed for {}", out.path),
        };
        writeln!(ctx.stdout, "{message}")?;
    }
    if !result.materialize.is_clean() {
        return Err(Error::Conflicts {
            count: result.materialize.conflicts.len(),
        });
    }
    Ok(())
}
