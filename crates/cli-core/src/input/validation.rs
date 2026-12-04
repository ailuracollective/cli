use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldError {
    Conflict { field: &'static str },
    Missing { field: &'static str },
    Validation { field: &'static str, reason: String },
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict { field } => write!(f, "conflicting values for '{field}'"),
            Self::Missing { field } => write!(f, "missing required field '{field}'"),
            Self::Validation { field, reason } => {
                write!(f, "invalid value for '{field}': {reason}")
            }
        }
    }
}

impl std::error::Error for FieldError {}
