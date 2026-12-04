use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use clap::{Arg, ArgMatches};

pub use self::group::Group;
use self::group::GroupAdapter;
use self::validation::{record_name, validate_name};
use crate::command::{Command, CommandContext, CommandMetadata, Services};
use crate::error::{CommandError, CommandResult};
use crate::execution::PlannedCommand;
use crate::execution::pipeline::{preparse_output_format, render_runtime_error};
use crate::output::{OutputFormat, render_error_json};

pub mod group;
pub mod validation;

pub use validation::RegistrationError;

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
        cmd = cmd
            .arg(
                Arg::new("output")
                    .short('o')
                    .long("output")
                    .global(true)
                    .value_name("FORMAT")
                    .help("Output format: human, json, raw")
                    .default_value("human")
                    .value_parser(["human", "json", "raw"]),
            )
            .arg(
                Arg::new("verbose")
                    .short('v')
                    .long("verbose")
                    .global(true)
                    .action(clap::ArgAction::SetTrue)
                    .help("Enable verbose diagnostics"),
            )
            .arg(
                Arg::new("interactive")
                    .short('i')
                    .long("interactive")
                    .global(true)
                    .action(clap::ArgAction::SetTrue)
                    .help("Force interactive prompting"),
            )
            .arg(
                Arg::new("non_interactive")
                    .long("non-interactive")
                    .visible_alias("ni")
                    .global(true)
                    .action(clap::ArgAction::SetTrue)
                    .help("Disable interactive prompting"),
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
                let verbose = matches.get_flag("verbose");
                let interactive = matches.get_flag("interactive");
                let non_interactive = matches.get_flag("non_interactive");
                if interactive && non_interactive {
                    let err = CommandError::invalid_usage(
                        "-i/--interactive and --non-interactive/--ni are mutually exclusive",
                    );
                    return render_runtime_error(
                        &err,
                        format,
                        &mut CommandContext {
                            stdout,
                            stderr,
                            format,
                            verbose,
                            services: Services::default(),
                        },
                    );
                }
                if interactive && !crate::interaction::is_tty() {
                    let err =
                        CommandError::invalid_usage("--interactive requires a terminal (TTY)");
                    return render_runtime_error(
                        &err,
                        format,
                        &mut CommandContext {
                            stdout,
                            stderr,
                            format,
                            verbose,
                            services: Services::default(),
                        },
                    );
                }
                // effective tty for prompting: explicit interactive wins (and we checked TTY), else auto false in JSON/non-interactive
                let effective_tty = if interactive {
                    true
                } else if non_interactive || matches!(format, OutputFormat::Json) {
                    false
                } else {
                    crate::interaction::is_tty()
                };
                let mut ctx = CommandContext {
                    stdout,
                    stderr,
                    format,
                    verbose,
                    services: Services {
                        prompter: None,
                        clipboard: None,
                        is_tty: effective_tty,
                    },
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
