use std::path::PathBuf;

use cli_core::{Authorization, CommandContext, PlannedCapabilities};
use serde::Serialize;

/// CLI input for `standards lock`.
#[derive(Debug, Clone, Serialize, clap::Args)]
pub struct LockInput {
    /// Repository whose adoption should be finalized.
    #[arg(long, short = 'p', value_name = "DIR", default_value = ".")]
    pub path: PathBuf,

    /// Show what would be written without touching anything.
    #[arg(long, short = 'd')]
    pub dry_run: bool,
}

impl LockInput {
    pub fn capabilities() -> PlannedCapabilities {
        PlannedCapabilities {
            dry_run: true,
            confirm: false,
            force: false,
        }
    }

    pub fn authorization(&self, ctx: &CommandContext<'_>) -> Authorization {
        Authorization {
            dry_run: self.dry_run,
            force: false,
            yes: false,
            interactive: ctx.services.is_tty,
        }
    }
}
