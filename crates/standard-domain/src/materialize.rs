use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::adoption::Adoption;
use crate::domain::artifacts::{ArtifactChangeset, ChangeKind};
use crate::render;
use ailura_versioning::snapshot::Snapshot;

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

enum Action {
    Create,
    Update,
    Unchanged,
    Conflict,
    Skip,
}

/// How one planned file compares with the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Missing,
    Same,
    Differs,
}

struct Planned {
    path: String,
    bytes: Vec<u8>,
    state: State,
}

/// What a run would produce, and how each file compares with the target.
pub struct Plan {
    origin: String,
    target: PathBuf,
    entries: Vec<Planned>,
}

impl Plan {
    /// Files that exist in the target with different content.
    pub fn conflicts(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|entry| entry.state == State::Differs)
            .map(|entry| entry.path.as_str())
            .collect()
    }

    /// Inject or replace a generated file in the plan.
    pub fn inject(&mut self, path: String, bytes: Vec<u8>) {
        let existing = fs::read(self.target.join(&path)).ok();
        let change = ArtifactChangeset::compare(&path, &bytes, existing.as_deref(), false);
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

/// Builds the plan without touching the target.
///
/// Rendering is pure ([`crate::render`]); this function only compares the result
/// with what the repository already has.
pub fn plan(snapshot: &Snapshot, adoption: &Adoption, target: &Path) -> Result<Plan, Error> {
    let mut entries = Vec::new();

    for rendered in render::render(snapshot, adoption)? {
        let existing = match fs::read(target.join(&rendered.path)) {
            Ok(bytes) => Some(bytes),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };
        let change =
            ArtifactChangeset::compare(&rendered.path, &rendered.bytes, existing.as_deref(), false);
        let state = match change.kind {
            ChangeKind::Create => State::Missing,
            ChangeKind::Update => State::Differs,
            ChangeKind::Unchanged => State::Same,
            ChangeKind::Conflict => State::Differs,
        };
        entries.push(Planned {
            path: rendered.path,
            bytes: rendered.bytes,
            state,
        });
    }

    Ok(Plan {
        origin: snapshot.origin().to_string(),
        target: target.to_path_buf(),
        entries,
    })
}

/// Writes the plan only if every conflict has been authorized.
pub fn apply(
    plan: Plan,
    overwrite: bool,
    dry_run: bool,
    stdout: &mut (impl Write + ?Sized),
) -> Result<Report, Error> {
    let mut report = Report::default();
    let blocked = !dry_run
        && !overwrite
        && plan
            .entries
            .iter()
            .any(|entry| entry.state == State::Differs);

    // Writing the report is best effort: a closed pipe must not leave the
    // repository half applied and the record unwritten.
    let _ = writeln!(stdout, "{} -> {}", plan.origin, plan.target.display());

    for entry in plan.entries {
        let action = match entry.state {
            State::Missing if blocked => Action::Skip,
            State::Missing => Action::Create,
            State::Same => Action::Unchanged,
            State::Differs if overwrite => Action::Update,
            State::Differs => Action::Conflict,
        };

        match action {
            Action::Create | Action::Update => {
                if !dry_run {
                    let destination = plan.target.join(&entry.path);
                    if let Some(parent) = destination.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&destination, &entry.bytes)?;
                }
                report.applied.push(entry.path.clone());
                if matches!(action, Action::Create) {
                    report.created += 1;
                } else {
                    report.updated += 1;
                }
            }
            Action::Unchanged => report.unchanged += 1,
            Action::Conflict => report.conflicts.push(entry.path.clone()),
            Action::Skip => {}
        }

        let _ = writeln!(stdout, "  {:<12} {}", label(&action, dry_run), entry.path);
    }

    let _ = writeln!(
        stdout,
        "{} created, {} updated, {} unchanged, {} conflict",
        report.created,
        report.updated,
        report.unchanged,
        report.conflicts.len()
    );

    if dry_run {
        let _ = writeln!(stdout, "dry run: nothing written");
    }

    Ok(report)
}

fn label(action: &Action, dry_run: bool) -> &'static str {
    match (action, dry_run) {
        (Action::Create, false) => "create",
        (Action::Create, true) => "would create",
        (Action::Update, false) => "update",
        (Action::Update, true) => "would update",
        (Action::Unchanged, _) => "unchanged",
        (Action::Conflict, _) => "conflict",
        (Action::Skip, _) => "skipped",
    }
}
