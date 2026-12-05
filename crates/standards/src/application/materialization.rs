use crate::domain::artifacts::{ArtifactChangeset, ChangeKind};
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub conflicts: Vec<String>,
    pub applied: Vec<String>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Missing,
    Same,
    Differs,
}

pub(crate) struct Planned {
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) state: State,
}

/// What a run would produce, and how each file compares with the target.
pub struct Plan {
    pub(crate) origin: String,
    pub(crate) target: PathBuf,
    pub(crate) entries: Vec<Planned>,
}

impl Plan {
    pub fn conflicts(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|entry| entry.state == State::Differs)
            .map(|entry| entry.path.as_str())
            .collect()
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let mut created = 0usize;
        let mut updated = 0usize;
        let mut unchanged = 0usize;
        for entry in &self.entries {
            match entry.state {
                State::Missing => created += 1,
                State::Differs => updated += 1,
                State::Same => unchanged += 1,
            }
        }
        (created, updated, unchanged)
    }

    pub fn inject(&mut self, path: String, bytes: Vec<u8>, existing: Option<&[u8]>) {
        let change = ArtifactChangeset::compare(&path, &bytes, existing, false);
        let state = match change.kind {
            ChangeKind::Create => State::Missing,
            ChangeKind::Update => State::Differs,
            ChangeKind::Unchanged => State::Same,
            ChangeKind::Conflict => State::Differs,
        };
        if let Some(entry) = self.entries.iter_mut().find(|e| e.path == path) {
            entry.bytes = bytes;
            entry.state = state;
        } else {
            self.entries.push(Planned { path, bytes, state });
            self.entries.sort_by(|l, r| l.path.cmp(&r.path));
        }
    }
}

/// One file this run would produce, before any comparison with the target.
pub struct Rendered {
    pub path: String,
    pub bytes: Vec<u8>,
}
