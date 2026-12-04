
use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::cli::{Standards, UpdateRequest};
use crate::standard::engine::{self, Mode};

#[derive(Debug, Clone, Serialize)]
pub struct UpdateOutput {
    pub command: &'static str,
    pub path: String,
    pub dry_run: bool,
    pub changed: bool,
    pub conflicts: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn run(
    group: &Standards,
    request: &UpdateRequest,
    ctx: &mut RunContext<'_>,
) -> Result<(), Error> {
    let common = engine::CommonRequest::from(request);
    let result = engine::run(group, Mode::Update, &common, ctx)?;
    let out = UpdateOutput {
        command: "update",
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
        if out.dry_run {
            writeln!(
                ctx.stdout,
                "dry-run: update plan evaluated for {}",
                out.path
            )?;
        } else {
            writeln!(ctx.stdout, "updated standards in {}", out.path)?;
        }
    }
    if !result.materialize.is_clean() {
        return Err(Error::Conflicts {
            count: result.materialize.conflicts.len(),
        });
    }
    Ok(())
}
