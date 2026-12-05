use std::io::IsTerminal;

/// Capabilities a prompter must provide.
pub trait Prompter {
    fn text(&self, question: &str, default: Option<&str>) -> Result<String, PromptError>;
    fn confirm(&self, question: &str, default: bool) -> Result<bool, PromptError>;
    fn select(&self, question: &str, choices: &[&str], cursor: usize)
    -> Result<usize, PromptError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptError {
    Cancelled,
    NoTerminal,
    Other(String),
}

impl std::fmt::Display for PromptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "prompt cancelled"),
            Self::NoTerminal => write!(f, "no terminal attached"),
            Self::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for PromptError {}

/// Whether stdin is a terminal.
pub fn is_tty() -> bool {
    std::io::stdin().is_terminal()
}

/// Resolve interaction mode from flags and TTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionMode {
    Interactive,
    NonInteractive,
}

pub fn resolve_mode(
    interactive_flag: bool,
    non_interactive_flag: bool,
    tty: bool,
) -> Result<InteractionMode, PromptError> {
    if interactive_flag && non_interactive_flag {
        return Err(PromptError::Other(
            "-i/--interactive and -ni/--non-interactive are mutually exclusive".to_string(),
        ));
    }
    if interactive_flag {
        return Ok(InteractionMode::Interactive);
    }
    if non_interactive_flag {
        return Ok(InteractionMode::NonInteractive);
    }
    if tty {
        Ok(InteractionMode::Interactive)
    } else {
        Ok(InteractionMode::NonInteractive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_conflict() {
        let err = resolve_mode(true, true, true).unwrap_err();
        assert!(err.to_string().contains("mutually exclusive"));
    }

    #[test]
    fn auto_uses_tty() {
        assert_eq!(
            resolve_mode(false, false, true).unwrap(),
            InteractionMode::Interactive
        );
        assert_eq!(
            resolve_mode(false, false, false).unwrap(),
            InteractionMode::NonInteractive
        );
    }

    #[test]
    fn no_tty_non_interactive_never_blocks() {
        assert_eq!(
            resolve_mode(false, false, false).unwrap(),
            InteractionMode::NonInteractive
        );
    }

    #[test]
    fn interactive_flag_forces_prompt_mode() {
        assert_eq!(
            resolve_mode(true, false, false).unwrap(),
            InteractionMode::Interactive
        );
    }

    struct CancelPrompter;
    impl Prompter for CancelPrompter {
        fn text(&self, _: &str, _: Option<&str>) -> Result<String, PromptError> {
            Err(PromptError::Cancelled)
        }
        fn confirm(&self, _: &str, _: bool) -> Result<bool, PromptError> {
            Err(PromptError::Cancelled)
        }
        fn select(&self, _: &str, _: &[&str], _: usize) -> Result<usize, PromptError> {
            Err(PromptError::Cancelled)
        }
    }

    #[test]
    fn cancellation_is_reported() {
        let p = CancelPrompter;
        let err = p.confirm("x", true).unwrap_err();
        assert_eq!(err, PromptError::Cancelled);
        assert_eq!(err.to_string(), "prompt cancelled");
    }
}
