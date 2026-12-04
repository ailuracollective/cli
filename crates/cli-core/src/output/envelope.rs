use serde::Serialize;

use crate::error::CommandError;

/// JSON error schema emitted by the runtime.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

impl ErrorEnvelope {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            error: ErrorBody {
                code: code.into(),
                message: message.into(),
            },
        }
    }
}

pub fn render_error_json(
    err: &CommandError,
    stdout: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    let envelope = ErrorEnvelope::new(err.code(), err.message_text());
    let json =
        serde_json::to_string(&envelope).map_err(|e| std::io::Error::other(e.to_string()))?;
    writeln!(stdout, "{json}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_envelope_schema_is_stable() {
        let env = ErrorEnvelope::new("invalid_usage", "bad flag");
        let json = serde_json::to_value(&env).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"error":{"code":"invalid_usage","message":"bad flag"}})
        );
    }
}
