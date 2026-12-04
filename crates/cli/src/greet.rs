use std::io::{self, Write};

use serde::Serialize;

use cli_core::command::{Command, CommandContext, CommandMetadata, CommandResult};
use cli_core::output::RenderOutput;

/// `ailura greet [--name <NAME>]`
pub struct Greet;

#[derive(Debug, clap::Args)]
pub struct GreetInput {
    /// Who to greet.
    #[arg(short, long, default_value = "world")]
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GreetOutput {
    pub message: String,
}

impl RenderOutput for GreetOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "{}", self.message)
    }
}

impl Command for Greet {
    type Input = GreetInput;
    type Output = GreetOutput;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("greet", "Print a greeting.")
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        Ok(GreetOutput {
            message: format!("Hello, {}!", input.name),
        })
    }
}
