use std::ffi::OsString;
use std::process::ExitCode;

use crate::command::CommandContext;
use crate::error::CommandError;
use crate::output::{OutputFormat, render_error_json};

pub fn preparse_output_format(args: &[OsString]) -> Option<OutputFormat> {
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

pub fn render_runtime_error(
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
            let _ = writeln!(ctx.stderr, "Error: {}", err.message_text());
        }
    }
    ExitCode::from(err.exit_code())
}
