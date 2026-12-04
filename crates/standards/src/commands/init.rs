use std::io::Write;

use crate::Error;
use crate::cli::{InitRequest, Standards};
use crate::standard::engine::{self, Mode};

pub(crate) mod flags;
pub(crate) mod handoff;
mod owners;
pub(crate) mod prompt;
pub(crate) mod schema;

/// Adopts the standard here: asks, installs, and records.
pub fn run(group: &Standards, request: &InitRequest, stdout: &mut impl Write) -> Result<(), Error> {
    let common = engine::CommonRequest::from(request);
    let result = engine::run(group, Mode::Init, &common, stdout)?;
    // The engine handles JSON output, handoff, and record writing.
    // Report conflicts as errors like before.
    if !result.materialize.is_clean() {
        return Err(Error::Conflicts {
            count: result.materialize.conflicts.len(),
        });
    }
    Ok(())
}
