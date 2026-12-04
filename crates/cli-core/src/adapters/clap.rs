use clap::{ArgMatches, Args, FromArgMatches};

use crate::error::CommandError;

/// Parse clap input into a typed command input.
pub fn parse_input<T: Args + FromArgMatches>(matches: &ArgMatches) -> Result<T, CommandError> {
    T::from_arg_matches(matches).map_err(|err| CommandError::invalid_usage(err.to_string()))
}
