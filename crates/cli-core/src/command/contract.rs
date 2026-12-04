use clap::{Args, FromArgMatches};
use serde::Serialize;

use super::context::CommandContext;
use super::metadata::CommandMetadata;
use crate::error::CommandResult;
use crate::output::{OutputFormat, RenderOutput};

/// A typed command contract. `Input` is parsed by Clap; `Output` is the command result.
pub trait Command {
    type Input: Args + FromArgMatches;
    type Output: Serialize + RenderOutput;

    fn metadata() -> CommandMetadata;

    fn supported_formats() -> &'static [OutputFormat] {
        &[OutputFormat::Human, OutputFormat::Json]
    }

    fn supports_verbose() -> bool {
        false
    }

    fn execute(
        &self,
        input: Self::Input,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output>;
}
