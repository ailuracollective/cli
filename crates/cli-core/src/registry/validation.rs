use std::fmt;

use crate::command::CommandMetadata;

#[derive(Clone)]
pub(crate) struct NameEntry {
    pub token: String,
    pub owner: String,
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
            Self::AliasMatchesName { name, alias } => write!(
                f,
                "command '{name}' has alias '{alias}' equal to its own name"
            ),
            Self::EmptyGroup { name } => write!(f, "group '{name}' has no commands"),
        }
    }
}

impl std::error::Error for RegistrationError {}

const RESERVED_GLOBALS: &[&str] = &[
    "help",
    "version",
    "output",
    "verbose",
    "interactive",
    "non-interactive",
    "ni",
];

pub(crate) fn validate_name(
    entries: &[NameEntry],
    meta: &CommandMetadata,
) -> Result<(), RegistrationError> {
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
        if RESERVED_GLOBALS.contains(alias) {
            return Err(RegistrationError::NameConflictsWithAlias {
                name: name.clone(),
                alias: (*alias).to_string(),
                existing: "global".to_string(),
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

pub(crate) fn record_name(entries: &mut Vec<NameEntry>, meta: &CommandMetadata) {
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
