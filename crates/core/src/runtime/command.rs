use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::process::ExitCode;

use clap::{Arg, ArgMatches, Args, FromArgMatches};
use serde::Serialize;

use crate::output::{OutputFormat, RenderOutput, render_error_json, render_json};
use crate::planned::{PlannedCommand, PlannedOutcome, run_planned};

/// Clipboard service abstraction for injectable handoff behavior.
pub trait Clipboard {
    fn copy(&self, text: &str) -> Result<(), String>;
}

/// Injectable runtime services.
pub struct Services<'a> {
    pub prompter: Option<&'a dyn crate::prompt::Prompter>,
    pub clipboard: Option<&'a dyn Clipboard>,
    pub is_tty: bool,
}

impl<'a> Default for Services<'a> {
    fn default() -> Self {
        Self {
            prompter: None,
            clipboard: None,
            is_tty: crate::prompt::is_tty(),
        }
    }
}

/// Metadata for a command or group. Names are stable CLI identifiers; aliases are optional.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandMetadata {
    pub name: &'static str,
    pub about: &'static str,
    pub aliases: &'static [&'static str],
}

impl CommandMetadata {
    pub const fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            name,
            about,
            aliases: &[],
        }
    }

    pub const fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
}

/// Explicit services available to command execution.
pub struct CommandContext<'a> {
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
    pub format: OutputFormat,
    pub verbose: bool,
    pub services: Services<'a>,
}

/// Stable, typed command error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    code: String,
    message: String,
    exit_code: u8,
    /// If true, the error was already written to stderr (transitional).
    reported: bool,
}

impl CommandError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, exit_code: u8) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            exit_code: exit_code.max(1),
            reported: false,
        }
    }

    pub fn invalid_usage(message: impl Into<String>) -> Self {
        Self::new("invalid_usage", message, 2)
    }

    pub fn runtime(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, message, 1)
    }

    pub fn message(message: impl Into<String>) -> Self {
        Self::runtime("error", message)
    }

    /// The command already reported its failure (legacy/transitional).
    pub fn reported() -> Self {
        Self {
            code: "error".to_string(),
            message: "command failed".to_string(),
            exit_code: 1,
            reported: true,
        }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message_text(&self) -> &str {
        &self.message
    }

    pub fn exit_code(&self) -> u8 {
        self.exit_code
    }

    pub fn is_reported(&self) -> bool {
        self.reported
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl From<io::Error> for CommandError {
    fn from(err: io::Error) -> Self {
        Self::runtime("io_error", err.to_string())
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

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

/// Errors produced while building a registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistrationError {
    DuplicateName {
        name: String,
    },
    DuplicateAlias {
        alias: String,
        name: String,
        existing: String,
    },
    NameConflictsWithAlias {
        name: String,
        alias: String,
        existing: String,
    },
    EmptyAlias {
        name: String,
    },
    AliasMatchesName {
        name: String,
        alias: String,
    },
    EmptyGroup {
        name: String,
    },
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateName { name } => write!(f, "duplicate command name '{name}'"),
            Self::DuplicateAlias {
                alias,
                name,
                existing,
            } => write!(
                f,
                "duplicate alias '{alias}' for command '{name}' conflicts with '{existing}'"
            ),
            Self::NameConflictsWithAlias {
                name,
                alias,
                existing,
            } => write!(
                f,
                "command name '{name}' conflicts with existing alias '{alias}' owned by '{existing}'"
            ),
            Self::EmptyAlias { name } => write!(f, "command '{name}' has an empty alias"),
            Self::AliasMatchesName { name, alias } => {
                write!(
                    f,
                    "command '{name}' has alias '{alias}' equal to its own name"
                )
            }
            Self::EmptyGroup { name } => write!(f, "group '{name}' has no commands"),
        }
    }
}

impl std::error::Error for RegistrationError {}

trait Registered {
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
            let prompter = ctx.services.prompter.ok_or_else(|| {
                CommandError::runtime(
                    "confirmation_unavailable",
                    "confirmation required but no prompter is available",
                )
            })?;
            prompter
                .confirm("Apply changes?", false)
                .map_err(|e| match e {
                    crate::prompt::PromptError::Cancelled => crate::planned::cancelled(),
                    crate::prompt::PromptError::NoTerminal => {
                        crate::planned::confirmation_required()
                    }
                    crate::prompt::PromptError::Other(msg) => {
                        CommandError::runtime("prompt_failed", msg)
                    }
                })
        };
        match run_planned(&self.command, input, ctx, auth, Some(&mut confirmer))? {
            PlannedOutcome::Simulated => Ok(()),
            PlannedOutcome::Applied(output) => render_by_format(&output, ctx),
            PlannedOutcome::AppliedWithHandoffError {
                output,
                handoff_error,
            } => {
                // Report actual applied state, then surface handoff failure.
                render_by_format(&output, ctx)?;
                Err(handoff_error)
            }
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

#[derive(Clone)]
struct NameEntry {
    token: String,
    owner: String,
}

fn validate_name(entries: &[NameEntry], meta: &CommandMetadata) -> Result<(), RegistrationError> {
    let name = meta.name.to_string();
    if entries.iter().any(|entry| entry.token == name) {
        return Err(RegistrationError::DuplicateName { name });
    }
    for alias in meta.aliases {
        if alias.is_empty() {
            return Err(RegistrationError::EmptyAlias { name });
        }
        if *alias == meta.name {
            return Err(RegistrationError::AliasMatchesName {
                name,
                alias: (*alias).to_string(),
            });
        }
        if let Some(existing) = entries.iter().find(|entry| entry.token == *alias) {
            return Err(RegistrationError::DuplicateAlias {
                alias: (*alias).to_string(),
                name,
                existing: existing.owner.clone(),
            });
        }
        if entries.iter().any(|entry| entry.owner == *alias) {
            let existing = entries
                .iter()
                .find(|entry| entry.owner == *alias)
                .unwrap()
                .owner
                .clone();
            return Err(RegistrationError::DuplicateAlias {
                alias: (*alias).to_string(),
                name,
                existing,
            });
        }
    }
    if let Some(existing) = entries
        .iter()
        .find(|entry| entry.token == name && entry.owner != name)
    {
        return Err(RegistrationError::NameConflictsWithAlias {
            name,
            alias: existing.token.clone(),
            existing: existing.owner.clone(),
        });
    }
    Ok(())
}

fn record_name(entries: &mut Vec<NameEntry>, meta: &CommandMetadata) {
    entries.push(NameEntry {
        token: meta.name.to_string(),
        owner: meta.name.to_string(),
    });
    for alias in meta.aliases {
        entries.push(NameEntry {
            token: (*alias).to_string(),
            owner: meta.name.to_string(),
        });
    }
}

/// A named command group containing statically registered commands.
pub struct Group {
    metadata: CommandMetadata,
    commands: Vec<Box<dyn Registered>>,
    names: Vec<NameEntry>,
    extra_args: Vec<clap::Arg>,
}

impl Group {
    pub fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            metadata: CommandMetadata::new(name, about),
            commands: Vec::new(),
            names: Vec::new(),
            extra_args: Vec::new(),
        }
    }

    pub fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.metadata = self.metadata.with_aliases(aliases);
        self
    }

    /// Adds a group-level clap argument (typically global).
    pub fn arg(mut self, arg: clap::Arg) -> Self {
        self.extra_args.push(arg);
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

    fn clap_command(&self) -> clap::Command {
        let mut cmd = clap::Command::new(self.metadata.name)
            .about(self.metadata.about)
            .subcommand_required(true)
            .arg_required_else_help(true)
            .disable_help_subcommand(true);
        if !self.metadata.aliases.is_empty() {
            cmd = cmd.visible_aliases(self.metadata.aliases);
        }
        for arg in &self.extra_args {
            cmd = cmd.arg(arg.clone());
        }
        for command in &self.commands {
            cmd = cmd.subcommand(command.clap_command());
        }
        cmd
    }

    fn dispatch(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()> {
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

    fn supported_formats_for_path(&self, matches: &ArgMatches) -> &'static [OutputFormat] {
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

struct GroupAdapter {
    group: Group,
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

/// Static CLI registry and single runtime.
pub struct Registry {
    name: &'static str,
    version: &'static str,
    about: &'static str,
    root: Group,
}

impl Registry {
    pub fn new(name: &'static str, version: &'static str, about: &'static str) -> Self {
        Self {
            name,
            version,
            about,
            root: Group::new(name, about),
        }
    }

    pub fn register<C: Command + 'static>(
        &mut self,
        command: C,
    ) -> Result<&mut Self, RegistrationError> {
        self.root.register(command)?;
        Ok(self)
    }

    pub fn register_planned<C: PlannedCommand + 'static>(
        &mut self,
        command: C,
    ) -> Result<&mut Self, RegistrationError> {
        self.root.register_planned(command)?;
        Ok(self)
    }

    pub fn register_group(&mut self, group: Group) -> Result<&mut Self, RegistrationError> {
        let meta = group.metadata;
        validate_name(&self.root.names, &meta)?;
        record_name(&mut self.root.names, &meta);
        self.root.commands.push(Box::new(GroupAdapter { group }));
        Ok(self)
    }

    pub fn register_raw(
        &mut self,
        metadata: CommandMetadata,
        command: clap::Command,
        handler: fn(&ArgMatches, &mut CommandContext<'_>) -> CommandResult<()>,
    ) -> Result<&mut Self, RegistrationError> {
        self.root.register_raw(
            metadata,
            command,
            &[OutputFormat::Human, OutputFormat::Json],
            handler,
        )?;
        Ok(self)
    }

    pub fn register_raw_with_formats(
        &mut self,
        metadata: CommandMetadata,
        command: clap::Command,
        supported_formats: &'static [OutputFormat],
        handler: fn(&ArgMatches, &mut CommandContext<'_>) -> CommandResult<()>,
    ) -> Result<&mut Self, RegistrationError> {
        self.root
            .register_raw(metadata, command, supported_formats, handler)?;
        Ok(self)
    }

    pub fn clap_command(&self) -> clap::Command {
        let mut cmd = self
            .root
            .clap_command()
            .name(self.name)
            .version(self.version)
            .about(self.about);
        cmd = cmd.arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .global(true)
                .value_name("FORMAT")
                .help("Output format: human, json, raw")
                .default_value("human")
                .value_parser(["human", "json", "raw"]),
        );
        cmd
    }

    pub fn run<I, T>(&self, args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> ExitCode
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
        let requested_format = preparse_output_format(&args).unwrap_or(OutputFormat::Human);
        let mut command = self.clap_command();
        match command.try_get_matches_from_mut(args.clone()) {
            Ok(matches) => {
                let format = matches
                    .get_one::<String>("output")
                    .map(|s| s.parse::<OutputFormat>().unwrap_or(OutputFormat::Human))
                    .unwrap_or(OutputFormat::Human);
                let mut ctx = CommandContext {
                    stdout,
                    stderr,
                    format,
                    verbose: false,
                    services: Services::default(),
                };
                // Validate format support against the selected command path.
                let supported = self.root.supported_formats_for_path(&matches);
                if !supported.contains(&format) {
                    let err = CommandError::invalid_usage(format!(
                        "output format '{}' is not supported by this command",
                        format.as_str()
                    ));
                    return render_runtime_error(&err, format, &mut ctx);
                }
                match self.root.dispatch(&matches, &mut ctx) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(err) => render_runtime_error(&err, format, &mut ctx),
                }
            }
            Err(err) => {
                let code = err.exit_code();
                let exit = ExitCode::from(u8::try_from(code).unwrap_or(1));
                // Preserve clap help/version output semantics.
                let is_usage = err.use_stderr();
                if !is_usage {
                    let rendered = err.to_string();
                    let _ = writeln!(stdout, "{}", rendered.trim_end_matches('\n'));
                    return exit;
                }
                if requested_format == OutputFormat::Json {
                    let msg = err.to_string();
                    let msg = msg.trim_end_matches('\n').to_string();
                    let structured = CommandError::invalid_usage(msg);
                    let _ = render_error_json(&structured, stdout);
                    return exit;
                }
                let rendered = err.to_string();
                let _ = writeln!(stderr, "{}", rendered.trim_end_matches('\n'));
                exit
            }
        }
    }
}

fn preparse_output_format(args: &[OsString]) -> Option<OutputFormat> {
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        let s = arg.to_string_lossy();
        if s == "--" {
            break;
        }
        if s == "-o" || s == "--output" {
            if let Some(value) = iter.next() {
                return value.to_string_lossy().parse::<OutputFormat>().ok();
            }
        }
        if let Some(value) = s.strip_prefix("--output=") {
            return value.parse::<OutputFormat>().ok();
        }
    }
    None
}

fn render_runtime_error(
    err: &CommandError,
    format: OutputFormat,
    ctx: &mut CommandContext<'_>,
) -> ExitCode {
    if err.is_reported() {
        return ExitCode::from(err.exit_code());
    }
    match format {
        OutputFormat::Json => {
            let _ = render_error_json(err, ctx.stdout);
        }
        OutputFormat::Human | OutputFormat::Raw => {
            let _ = writeln!(ctx.stderr, "error: {}", err.message_text());
        }
    }
    ExitCode::from(err.exit_code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::RenderOutput;

    struct Hello;

    #[derive(clap::Args)]
    struct HelloInput {
        #[arg(short, long, default_value = "world")]
        name: String,
    }

    #[derive(Serialize)]
    struct HelloOut {
        greeting: String,
    }

    impl RenderOutput for HelloOut {
        fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
            writeln!(stdout, "{}", self.greeting)
        }
    }

    impl Command for Hello {
        type Input = HelloInput;
        type Output = HelloOut;

        fn metadata() -> CommandMetadata {
            CommandMetadata::new("hello", "Say hello")
        }

        fn execute(
            &self,
            input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(HelloOut {
                greeting: format!("Hello, {}!", input.name),
            })
        }
    }

    struct Hola;

    #[derive(clap::Args)]
    struct HolaInput {}

    #[derive(Serialize)]
    struct EmptyOut;
    impl RenderOutput for EmptyOut {
        fn render_human(&self, _stdout: &mut dyn Write) -> io::Result<()> {
            Ok(())
        }
    }

    impl Command for Hola {
        type Input = HolaInput;
        type Output = EmptyOut;
        fn metadata() -> CommandMetadata {
            CommandMetadata::new("hola", "Say hola").with_aliases(&["hello"])
        }
        fn execute(
            &self,
            _input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(EmptyOut)
        }
    }

    struct BadAlias;
    #[derive(clap::Args)]
    struct BadAliasInput {}
    impl Command for BadAlias {
        type Input = BadAliasInput;
        type Output = EmptyOut;
        fn metadata() -> CommandMetadata {
            CommandMetadata::new("bad", "Bad").with_aliases(&[""])
        }
        fn execute(
            &self,
            _input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(EmptyOut)
        }
    }

    struct SelfAlias;
    #[derive(clap::Args)]
    struct SelfAliasInput {}
    impl Command for SelfAlias {
        type Input = SelfAliasInput;
        type Output = EmptyOut;
        fn metadata() -> CommandMetadata {
            CommandMetadata::new("selfy", "Self").with_aliases(&["selfy"])
        }
        fn execute(
            &self,
            _input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(EmptyOut)
        }
    }

    #[test]
    fn duplicate_name_is_rejected() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        assert!(registry.register(Hello).is_ok());
        let err = registry.register(Hello).err().unwrap();
        assert_eq!(
            err,
            RegistrationError::DuplicateName {
                name: "hello".to_string()
            }
        );
    }

    #[test]
    fn duplicate_alias_is_rejected() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        assert!(registry.register(Hello).is_ok());
        let err = registry.register(Hola).err().unwrap();
        assert_eq!(
            err,
            RegistrationError::DuplicateAlias {
                alias: "hello".to_string(),
                name: "hola".to_string(),
                existing: "hello".to_string()
            }
        );
    }

    #[test]
    fn empty_alias_is_rejected() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        let err = registry.register(BadAlias).err().unwrap();
        assert_eq!(
            err,
            RegistrationError::EmptyAlias {
                name: "bad".to_string()
            }
        );
    }

    #[test]
    fn alias_matching_name_is_rejected() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        let err = registry.register(SelfAlias).err().unwrap();
        assert_eq!(
            err,
            RegistrationError::AliasMatchesName {
                name: "selfy".to_string(),
                alias: "selfy".to_string()
            }
        );
    }

    #[test]
    fn minimal_command_registers_without_alias() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        assert!(registry.register(Hello).is_ok());
        let cmd = registry.clap_command();
        let sub = cmd.find_subcommand("hello").expect("hello registered");
        let aliases: Vec<_> = sub.get_visible_aliases().collect();
        assert!(
            aliases.is_empty(),
            "minimal command must not have aliases: {aliases:?}"
        );
    }

    #[test]
    fn dispatch_runs_registered_command() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        assert!(registry.register(Hello).is_ok());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = registry.run(["app", "hello", "--name", "Ailura"], &mut out, &mut err);
        assert_eq!(code, std::process::ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), "Hello, Ailura!\n");
        assert!(err.is_empty());
    }

    #[test]
    fn help_is_rendered_for_registered_commands() {
        let mut registry = Registry::new("app", "0.0.0", "test");
        assert!(registry.register(Hello).is_ok());
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = registry.run(["app", "--help"], &mut out, &mut err);
        assert_eq!(code, std::process::ExitCode::SUCCESS);
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("hello"));
        assert!(out.contains("Say hello"));
        assert!(err.is_empty());
    }
}
