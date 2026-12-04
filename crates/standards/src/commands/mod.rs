pub mod artifacts;
pub mod init;
pub mod lock;
pub mod sync;
pub mod update;
pub mod versions;

use crate::{Error, GitHub, Store};

/// Wires the real remote and the user's store for one command invocation.
///
/// Commands are the composition root: the policy modules below them only see the
/// `Transport` and `Store` ports, so they stay testable with fakes.
pub(crate) fn compose(repo: &str) -> Result<(GitHub, Store), Error> {
    Ok((GitHub::new(repo)?, Store::open()?))
}
