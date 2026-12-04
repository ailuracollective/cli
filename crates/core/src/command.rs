use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::process::ExitCode;

use clap::{ArgMatches, Args, FromArgMatches};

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
}

/// Error returned by command execution or runtime dispatch.
#[derive(Debug)]
pub enum CommandError {
    Message(String),
    /// The command already reported its failure.
    Reported,
    Io(io::Error),
}

impl CommandError {
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    pub fn reported() -> Self {
        Self::Reported
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(message) => f.write_str(message),
            Self::Reported => f.write_str("command failed"),
            Self::Io(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for CommandError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Message(_) | Self::Reported => None,
            Self::Io(err) => Some(err),
        }
    }
}

impl From<io::Error> for CommandError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

/// A typed command contract. `Input` is parsed by Clap; `Output` is the command result.
pub trait Command {
    type Input: Args + FromArgMatches;
    type Output;

    fn metadata() -> CommandMetadata;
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
            .map_err(|err| CommandError::message(err.to_string()))?;
        self.command.execute(input, ctx).map(|_| ())
    }
}

#[derive(Clone)]
struct NameEntry {
    token: String,
    owner: String,
}

fn validate_name(entries: &[NameEntry], meta: &CommandMetadata) -> Result<(), RegistrationError> {
    let name = meta.name.to_string();
    if let Some(existing) = entries.iter().find(|entry| entry.token == name) {
        return Err(RegistrationError::DuplicateName {
            name: existing.owner.clone(),
        });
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
            // alias collides with another command's primary name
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
    // name collides with existing alias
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
    // alias collides with existing primary name
    for alias in meta.aliases {
        if let Some(existing) = entries.iter().find(|entry| entry.token == *alias) {
            return Err(RegistrationError::DuplicateAlias {
                alias: (*alias).to_string(),
                name: meta.name.to_string(),
                existing: existing.owner.clone(),
            });
        }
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
}

impl Group {
    pub fn new(name: &'static str, about: &'static str) -> Self {
        Self {
            metadata: CommandMetadata::new(name, about),
            commands: Vec::new(),
            names: Vec::new(),
        }
    }

    pub fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.metadata = self.metadata.with_aliases(aliases);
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

    /// Registers a pre-built adapted clap command (transitional composition).
    pub fn register_raw(
        &mut self,
        metadata: CommandMetadata,
        command: clap::Command,
        handler: fn(&ArgMatches, &mut CommandContext<'_>) -> CommandResult<()>,
    ) -> Result<&mut Self, RegistrationError> {
        validate_name(&self.names, &metadata)?;
        record_name(&mut self.names, &metadata);
        self.commands.push(Box::new(RawCommand {
            metadata,
            command,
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
        for command in &self.commands {
            cmd = cmd.subcommand(command.clap_command());
        }
        cmd
    }

    fn dispatch(&self, matches: &ArgMatches, ctx: &mut CommandContext<'_>) -> CommandResult<()> {
        let Some((name, submatches)) = matches.subcommand() else {
            return Err(CommandError::message("no subcommand provided"));
        };
        let command = self
            .commands
            .iter()
            .find(|command| {
                let meta = command.metadata();
                meta.name == name || meta.aliases.contains(&name)
            })
            .ok_or_else(|| CommandError::message(format!("unknown command '{name}'")))?;
        command.execute(submatches, ctx)
    }
}

struct RawCommand {
    metadata: CommandMetadata,
    command: clap::Command,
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
        self.root.register_raw(metadata, command, handler)?;
        Ok(self)
    }

    pub fn clap_command(&self) -> clap::Command {
        self.root
            .clap_command()
            .name(self.name)
            .version(self.version)
            .about(self.about)
    }

    pub fn run<I, T>(&self, args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> ExitCode
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let mut command = self.clap_command();
        match command.try_get_matches_from_mut(args) {
            Ok(matches) => {
                let mut ctx = CommandContext { stdout, stderr };
                match self.root.dispatch(&matches, &mut ctx) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(CommandError::Reported) => ExitCode::FAILURE,
                    Err(err) => {
                        let _ = writeln!(ctx.stderr, "error: {err}");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(err) => {
                let code = err.exit_code();
                let stream: &mut dyn Write = if err.use_stderr() { stderr } else { stdout };
                let rendered = err.to_string();
                let _ = writeln!(stream, "{}", rendered.trim_end_matches('\n'));
                ExitCode::from(u8::try_from(code).unwrap_or(1))
            }
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hello;

    #[derive(clap::Args)]
    struct HelloInput {
        #[arg(short, long, default_value = "world")]
        name: String,
    }

    impl Command for Hello {
        type Input = HelloInput;
        type Output = ();

        fn metadata() -> CommandMetadata {
            CommandMetadata::new("hello", "Say hello")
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

    struct Hola;

    #[derive(clap::Args)]
    struct HolaInput {}

    impl Command for Hola {
        type Input = HolaInput;
        type Output = ();

        fn metadata() -> CommandMetadata {
            CommandMetadata::new("hola", "Say hola").with_aliases(&["hello"])
        }

        fn execute(
            &self,
            _input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(())
        }
    }

    struct BadAlias;

    #[derive(clap::Args)]
    struct BadAliasInput {}

    impl Command for BadAlias {
        type Input = BadAliasInput;
        type Output = ();

        fn metadata() -> CommandMetadata {
            CommandMetadata::new("bad", "Bad").with_aliases(&[""])
        }

        fn execute(
            &self,
            _input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(())
        }
    }

    struct SelfAlias;

    #[derive(clap::Args)]
    struct SelfAliasInput {}

    impl Command for SelfAlias {
        type Input = SelfAliasInput;
        type Output = ();

        fn metadata() -> CommandMetadata {
            CommandMetadata::new("selfy", "Self").with_aliases(&["selfy"])
        }

        fn execute(
            &self,
            _input: Self::Input,
            _ctx: &mut CommandContext<'_>,
        ) -> CommandResult<Self::Output> {
            Ok(())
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
        assert_eq!(err.to_string(), "duplicate command name 'hello'");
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
                existing: "hello".to_string(),
            }
        );
        assert_eq!(
            err.to_string(),
            "duplicate alias 'hello' for command 'hola' conflicts with 'hello'"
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
        assert_eq!(err.to_string(), "command 'bad' has an empty alias");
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
        assert_eq!(
            err.to_string(),
            "command 'selfy' has alias 'selfy' equal to its own name"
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
