use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use ailura_core::{RegistrationError, Registry};

/// Entry point shared by every binary.
pub fn run() -> ExitCode {
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    run_with(std::env::args_os(), &mut stdout, &mut stderr)
}

/// Testable entry point shared by every binary.
pub fn run_with<I, T>(args: I, stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match registry() {
        Ok(registry) => ailura_core::run_with_registry(&registry, args, stdout, stderr),
        Err(err) => {
            let _ = writeln!(stderr, "error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Builds the CLI registry. This is the composition root.
pub fn registry() -> Result<Registry, RegistrationError> {
    let mut registry = Registry::new(
        "ailura",
        env!("CARGO_PKG_VERSION"),
        "Ailura command line interface.",
    );
    registry.register(ailura_core::commands::version::Version {
        name: "ailura",
        version: env!("CARGO_PKG_VERSION"),
    })?;

    #[cfg(feature = "standards")]
    register_standards(&mut registry)?;

    Ok(registry)
}

#[cfg(feature = "standards")]
fn register_standards(registry: &mut Registry) -> Result<(), RegistrationError> {
    use ailura_core::{CommandContext, CommandError, CommandMetadata, Group, OutputFormat};
    use clap::{ArgMatches, Args, FromArgMatches};

    let mut group = Group::new(
        "standards",
        "Inspect the GitHub standard used across ailuracollective repositories.",
    )
    .with_aliases(&["s"]);
    for arg in standards::ScopeArgs::group_args() {
        group = group.arg(arg);
    }

    group.register(standards::commands::list::List)?;
    group.register(standards::commands::show::Show)?;
    group.register(standards::commands::versions::Versions)?;

    // Raw adapters for standards commands not migrated in #10 (init/update/lock/sync).
    #[derive(clap::Args)]
    struct InitInput {
        #[command(flatten)]
        scope: standards::ScopeArgs,
        #[command(flatten)]
        request: standards::InitRequest,
    }
    #[derive(clap::Args)]
    struct UpdateInput {
        #[command(flatten)]
        scope: standards::ScopeArgs,
        #[command(flatten)]
        request: standards::UpdateRequest,
    }
    #[derive(clap::Args)]
    struct LockInput {
        #[command(flatten)]
        scope: standards::ScopeArgs,
        #[command(flatten)]
        request: standards::LockRequest,
    }
    #[derive(clap::Args)]
    struct SyncInput {
        #[command(flatten)]
        refs: standards::RefArgs,
        #[command(flatten)]
        request: standards::SyncRequest,
    }

    fn run_standards(
        scope: standards::ScopeArgs,
        command: standards::Command,
        ctx: &mut CommandContext<'_>,
    ) -> Result<(), CommandError> {
        let group = standards::Group { scope, command };
        let mut run_ctx = standards::RunContext {
            stdout: ctx.stdout,
            stderr: ctx.stderr,
            format: ctx.format,
            verbose: ctx.verbose,
        };
        standards::execute(&group, &mut run_ctx).map_err(|e| e.to_command_error())
    }

    group.register_raw(
        CommandMetadata::new(
            "init",
            "Adopt the standard here: install its artifacts and record the adoption.",
        )
        .with_aliases(&["i"]),
        InitInput::augment_args(clap::Command::new("init")),
        &[OutputFormat::Human, OutputFormat::Json],
        |matches: &ArgMatches, ctx: &mut CommandContext<'_>| {
            let input = InitInput::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            run_standards(input.scope, standards::Command::Init(input.request), ctx)
        },
    )?;

    group.register_raw(
        CommandMetadata::new(
            "update",
            "Update an existing adoption while preserving local configuration and authorized deviations.",
        )
        .with_aliases(&["u"]),
        UpdateInput::augment_args(clap::Command::new("update")),
        &[OutputFormat::Human, OutputFormat::Json],
        |matches: &ArgMatches, ctx: &mut CommandContext<'_>| {
            let input = UpdateInput::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            run_standards(input.scope, standards::Command::Update(input.request), ctx)
        },
    )?;

    group.register_raw(
        CommandMetadata::new(
            "lock",
            "Finalize the adoption record after implementation and required adaptations are completed.",
        )
        .with_aliases(&["l"]),
        LockInput::augment_args(clap::Command::new("lock")),
        &[OutputFormat::Human, OutputFormat::Json],
        |matches: &ArgMatches, ctx: &mut CommandContext<'_>| {
            let input = LockInput::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            run_standards(input.scope, standards::Command::Lock(input.request), ctx)
        },
    )?;

    group.register_raw(
        CommandMetadata::new(
            "sync",
            "Sync standard labels from the repository's final .github/labels.yml.",
        )
        .with_aliases(&["sy"]),
        SyncInput::augment_args(clap::Command::new("sync")),
        &[OutputFormat::Human, OutputFormat::Json],
        |matches: &ArgMatches, ctx: &mut CommandContext<'_>| {
            let input = SyncInput::from_arg_matches(matches)
                .map_err(|e| CommandError::invalid_usage(e.to_string()))?;
            run_standards(
                input.refs.into(),
                standards::Command::Sync(input.request),
                ctx,
            )
        },
    )?;

    registry.register_group(group)?;
    Ok(())
}
