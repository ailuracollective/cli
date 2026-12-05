use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::application::engine::{self, Mode};
use crate::commands::shared::scope::ScopeArgs;

#[derive(Debug, Clone, Serialize)]
pub struct AdoptionOutput {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub changed: bool,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

pub(crate) fn run_adoption(
    scope: &ScopeArgs,
    mode: Mode,
    command: &'static str,
    common: &engine::CommonRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let result = engine::run(scope, mode, common, ctx)?;
    let out = AdoptionOutput {
        command,
        path: common.path.display().to_string(),
        dry_run: common.dry_run,
        changed: result.materialize.created + result.materialize.updated > 0,
        conflicts: result.materialize.conflicts.clone(),
        warnings: result.warnings.clone(),
    };
    if ctx.format == cli_core::OutputFormat::Json {
        cli_core::output::write_json_line(ctx.stdout, &out)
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
