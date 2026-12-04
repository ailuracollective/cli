use std::io::Write;

use crate::Error;
use crate::cli::{Standards, UpdateRequest};
use crate::standard::engine::{self, Mode};

pub fn run(
    group: &Standards,
    request: &UpdateRequest,
    stdout: &mut impl Write,
) -> Result<(), Error> {
    let common = engine::CommonRequest::from(request);
    let result = engine::run(group, Mode::Update, &common, stdout)?;
    if !result.materialize.is_clean() {
        return Err(Error::Conflicts {
            count: result.materialize.conflicts.len(),
        });
    }
    Ok(())
}
