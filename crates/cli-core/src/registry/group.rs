use clap::{ArgMatches, Args, FromArgMatches};

use super::validation::{NameEntry, RegistrationError, record_name, validate_name};
use crate::command::{Command, CommandContext, CommandMetadata};
use crate::error::{CommandError, CommandResult};
use crate::execution::{PlannedCommand, PlannedOutcome, run_planned};
use crate::output::{OutputFormat, RenderOutput, render_json};

pub(crate) trait Registered {
    fn metadata(&self) -> CommandMetadata;
    fn clap_command(&self) -> clap::Command;
    fn execute(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()>;
    fn supported_formats_for(&self, matches: &ArgMatches) -> &'static [OutputFormat];
}

struct TypedCommand<C: Command> {
    command: C,
}

impl<C: Command> Registered for TypedCommand<C> {
    fn metadata(&self) -> CommandMetadata {
        C::metadata()
    }

    fn clap_command(&self) -> clap::Command {
        let meta = C::metadata();
        let mut cmd = C::Input::augment_args(clap::Command::new(meta.name))
            .about(meta.about)
            .disable_help_subcommand(true);
        if !meta.aliases.is_empty() {
            cmd = cmd.visible_aliases(meta.aliases);
        }
        cmd
    }

    fn execute(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()> {
        let input = C::Input::from_arg_matches(matches)
            .map_err(|err| CommandError::invalid_usage(err.to_string()))?;
        let output = self.command.execute(input, ctx)?;
        render_by_format(&output, ctx)
    }

    fn supported_formats_for(&self, _matches: &ArgMatches) -> &'static [OutputFormat] {
        C::supported_formats()
    }
}

struct TypedPlannedCommand<C: PlannedCommand> {
    command: C,
}

impl<C: PlannedCommand> Registered for TypedPlannedCommand<C> {
    fn metadata(&self) -> CommandMetadata {
        C::metadata()
    }

    fn clap_command(&self) -> clap::Command {
        let meta = C::metadata();
        let mut cmd = C::Input::augment_args(clap::Command::new(meta.name))
            .about(meta.about)
            .disable_help_subcommand(true);
        if !meta.aliases.is_empty() {
            cmd = cmd.visible_aliases(meta.aliases);
        }
        cmd
    }

    fn execute(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()> {
        let input = C::Input::from_arg_matches(matches)
            .map_err(|err| CommandError::invalid_usage(err.to_string()))?;
        let caps = C::capabilities();
        let auth = C::authorization(&input, ctx);
        if auth.dry_run && !caps.dry_run {
            return Err(CommandError::invalid_usage(
                "--dry-run is not supported by this command",
            ));
        }
        if auth.yes && !caps.confirm {
            return Err(CommandError::invalid_usage(
                "--yes is not supported by this command",
            ));
        }
        if auth.force && !caps.force {
            return Err(CommandError::invalid_usage(
                "--force is not supported by this command",
            ));
        }
        let mut confirmer = |plan: &C::Plan, ctx: &mut CommandContext<'_>| -> CommandResult<bool> {
            let _ = plan;
            if ctx.format == OutputFormat::Json || !ctx.services.is_tty {
                return Err(crate::execution::confirmation_required());
            }
            let prompter = ctx.services.prompter.ok_or_else(|| {
                CommandError::runtime(
                    "confirmation_unavailable",
                    "confirmation required but no prompter is available",
                )
            })?;
            prompter
                .confirm("Apply changes?", false)
                .map_err(|e| match e {
                    crate::interaction::PromptError::Cancelled => crate::execution::cancelled(),
                    crate::interaction::PromptError::NoTerminal => {
                        crate::execution::confirmation_required()
                    }
                    crate::interaction::PromptError::Other(msg) => {
                        CommandError::runtime("prompt_failed", msg)
                    }
                })
        };
        match run_planned(&self.command, input, ctx, auth, Some(&mut confirmer))? {
            PlannedOutcome::Simulated(simulation) => render_by_format(&simulation, ctx),
            PlannedOutcome::Applied(output) => render_by_format(&output, ctx),
            PlannedOutcome::AppliedWithHandoffError {
                output,
                handoff_error,
            } => render_applied_with_handoff_error(&output, &handoff_error, ctx),
        }
    }

    fn supported_formats_for(&self, _matches: &ArgMatches) -> &'static [OutputFormat] {
        C::supported_formats()
    }
}

fn render_by_format<T: RenderOutput>(
    output: &T,
    ctx: &mut CommandContext<'_>,
) -> CommandResult<()> {
    match ctx.format {
        OutputFormat::Human => output.render_human(ctx.stdout).map_err(CommandError::from),
        OutputFormat::Json => render_json(output, ctx.stdout),
        OutputFormat::Raw => output.render_raw(ctx.stdout),
    }
}

fn render_applied_with_handoff_error<T: RenderOutput>(
    output: &T,
    handoff_error: &CommandError,
    ctx: &mut CommandContext<'_>,
) -> CommandResult<()> {
    match ctx.format {
        OutputFormat::Json => {
            // One JSON document containing the applied result and the handoff failure.
            let value = serde_json::to_value(output)
                .map_err(|e| CommandError::runtime("json_serialization", e.to_string()))?;
            let doc = serde_json::json!({
                "status": "applied_with_handoff_error",
                "result": value,
                "error": {
                    "code": handoff_error.code(),
                    "message": handoff_error.message_text(),
                }
            });
            crate::output::write_json_line(ctx.stdout, &doc)
                .map_err(|e| CommandError::runtime("io_error", e.to_string()))?;
            Err(CommandError::new(
                handoff_error.code().to_string(),
                handoff_error.message_text().to_string(),
                handoff_error.exit_code(),
            )
            .with_reported())
        }
        OutputFormat::Human | OutputFormat::Raw => {
            // Preserve actual applied state on stdout, then surface handoff failure.
            render_by_format(output, ctx)?;
            Err(handoff_error.clone())
        }
    }
}

/// A named command group containing statically registered commands.
pub struct Group {
    pub(crate) metadata: CommandMetadata,
    pub(crate) commands: Vec<Box<dyn Registered>>,
    pub(crate) names: Vec<NameEntry>,
    pub(crate) args: Vec<clap::Arg>,
}

impl Group {
    pub fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            metadata: CommandMetadata::new(name, about),
            commands: Vec::new(),
            names: Vec::new(),
            args: Vec::new(),
        }
    }

    pub fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.metadata = self.metadata.with_aliases(aliases);
        self
    }

    pub fn arg(mut self, arg: impl Into<clap::Arg>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn register<C: Command + 'static>(
        &mut self,
        command: C,
    ) -> Result<&mut Self, RegistrationError> {
        let meta = C::metadata();
        validate_name(&self.names, &meta)?;
        record_name(&mut self.names, &meta);
        self.commands.push(Box::new(TypedCommand { command }));
        Ok(self)
    }

    pub fn register_planned<C: PlannedCommand + 'static>(
        &mut self,
        command: C,
    ) -> Result<&mut Self, RegistrationError> {
        let meta = C::metadata();
        validate_name(&self.names, &meta)?;
        record_name(&mut self.names, &meta);
        self.commands
            .push(Box::new(TypedPlannedCommand { command }));
        Ok(self)
    }

    /// Registers a pre-built adapted clap command (transitional composition).
    pub fn register_raw(
        &mut self,
        metadata: CommandMetadata,
        command: clap::Command,
        supported_formats: &'static [OutputFormat],
        handler: fn(&ArgMatches, &mut CommandContext<'_>) -> CommandResult<()>,
    ) -> Result<&mut Self, RegistrationError> {
        validate_name(&self.names, &metadata)?;
        record_name(&mut self.names, &metadata);
        self.commands.push(Box::new(RawCommand {
            metadata,
            command,
            supported_formats,
            handler,
        }));
        Ok(self)
    }

    pub(crate) fn clap_command(&self) -> clap::Command {
        let mut cmd = clap::Command::new(self.metadata.name)
            .about(self.metadata.about)
            .subcommand_required(true)
            .arg_required_else_help(true)
            .disable_help_subcommand(true);
        if !self.metadata.aliases.is_empty() {
            cmd = cmd.visible_aliases(self.metadata.aliases);
        }
        for arg in &self.args {
            cmd = cmd.arg(arg.clone());
        }
        for command in &self.commands {
            cmd = cmd.subcommand(command.clap_command());
        }
        cmd
    }

    pub(crate) fn dispatch(
        &self,
        matches: &ArgMatches,
        ctx: &mut CommandContext<'_>,
    ) -> CommandResult<()> {
        let Some((name, submatches)) = matches.subcommand() else {
            return Err(CommandError::invalid_usage("no subcommand provided"));
        };
        let command = self
            .commands
            .iter()
            .find(|command| {
                let meta = command.metadata();
                meta.name == name || meta.aliases.contains(&name)
            })
            .ok_or_else(|| CommandError::invalid_usage(format!("unknown command '{name}'")))?;
        if !command
            .supported_formats_for(submatches)
            .contains(&ctx.format)
        {
            return Err(CommandError::invalid_usage(format!(
                "output format '{}' is not supported by '{}'",
                ctx.format.as_str(),
                command.metadata().name
            )));
        }
        command.execute(submatches, ctx)
    }

    pub(crate) fn supported_formats_for_path(
        &self,
        matches: &ArgMatches,
    ) -> &'static [OutputFormat] {
        let Some((name, submatches)) = matches.subcommand() else {
            return &[OutputFormat::Human, OutputFormat::Json];
        };
        let Some(command) = self.commands.iter().find(|command| {
            let meta = command.metadata();
            meta.name == name || meta.aliases.contains(&name)
        }) else {
            return &[OutputFormat::Human, OutputFormat::Json];
        };
        command.supported_formats_for(submatches)
    }
}

struct RawCommand {
    metadata: CommandMetadata,
    command: clap::Command,
    supported_formats: &'static [OutputFormat],
    handler: fn(&ArgMatches, &mut CommandContext<'_>) -> CommandResult<()>,
}

impl Registered for RawCommand {
    fn metadata(&self) -> CommandMetadata {
        self.metadata
    }

    fn clap_command(&self) -> clap::Command {
        let mut cmd = self
            .command
            .clone()
            .name(self.metadata.name)
            .about(self.metadata.about)
            .disable_help_subcommand(true);
        if !self.metadata.aliases.is_empty() {
            cmd = cmd.visible_aliases(self.metadata.aliases);
        }
        cmd
    }

    fn execute(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()> {
        (self.handler)(matches, ctx)
    }

    fn supported_formats_for(&self, _matches: &ArgMatches) -> &'static [OutputFormat] {
        self.supported_formats
    }
}

pub(super) struct GroupAdapter {
    pub(super) group: Group,
}

impl Registered for GroupAdapter {
    fn metadata(&self) -> CommandMetadata {
        self.group.metadata
    }

    fn clap_command(&self) -> clap::Command {
        self.group.clap_command()
    }

    fn execute(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()> {
        self.group.dispatch(matches, ctx)
    }

    fn supported_formats_for(&self, matches: &ArgMatches) -> &'static [OutputFormat] {
        self.group.supported_formats_for_path(matches)
    }
}
