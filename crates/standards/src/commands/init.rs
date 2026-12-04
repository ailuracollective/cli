
use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::cli::{InitRequest, Standards};
use crate::standard::engine::{self, Mode};

pub(crate) mod flags;
pub(crate) mod handoff;
mod owners;
pub(crate) mod prompt;
pub(crate) mod schema;

#[derive(Debug, Clone, Serialize)]
pub struct InitOutput {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub changed: bool,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

/// Adopts the standard here: asks, installs, and records.
pub fn run(
    group: &Standards,
    request: &InitRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let common = engine::CommonRequest::from(request);
    let result = engine::run(group, Mode::Init, &common, ctx)?;
    let out = InitOutput {
        command: "init",
        path: request.path.display().to_string(),
        dry_run: request.dry_run,
        changed: result.materialize.created + result.materialize.updated > 0,
        conflicts: result.materialize.conflicts.clone(),
        warnings: result.warnings.clone(),
    };
    if ctx.format == ailura_core::OutputFormat::Json {
        writeln!(
            ctx.stdout,
            "{}",
            serde_json::to_string(&out).map_err(|e| Error::Remote(e.to_string()))?
        )?;
    } else {
        // human/summary already streamed to stderr as diagnostics; emit final result line to stdout.
        if out.dry_run {
            writeln!(ctx.stdout, "dry-run: init plan evaluated for {}", out.path)?;
        } else {
            writeln!(ctx.stdout, "initialized standards in {}", out.path)?;
        }
    }
    if !result.materialize.is_clean() {
        return Err(Error::Conflicts {
            count: result.materialize.conflicts.len(),
        });
    }
    Ok(())
}
