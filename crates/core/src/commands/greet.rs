use crate::command::{Command, CommandContext, CommandMetadata, CommandResult};

/// `ailura greet [--name <NAME>]`
pub struct Greet;

#[derive(Debug, clap::Args)]
pub struct GreetInput {
    /// Who to greet.
    #[arg(short, long, default_value = "world")]
    pub name: String,
}

impl Command for Greet {
    type Input = GreetInput;
    type Output = ();

    fn metadata() -> CommandMetadata {
        CommandMetadata::new("greet", "Print a greeting.")
    }

    fn execute(
        &self,
        input: Self::Input,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<Self::Output> {
        writeln!(ctx.stdout, "Hello, {}!", input.name)?;
        Ok(())
    }
}
