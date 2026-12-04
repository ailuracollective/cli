use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::standard::adoption::Adoption;
use crate::standard::render;
use crate::version::snapshot::Snapshot;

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
        let state = match fs::read(self.target.join(&path)) {
            Ok(existing) if existing == bytes => State::Same,
            Ok(_) => State::Differs,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => State::Missing,
            Err(_) => State::Differs,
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
/// Rendering is pure ([`crate::standard::render`]); this function only compares the result
/// with what the repository already has.
pub fn plan(snapshot: &Snapshot, adoption: &Adoption, target: &Path) -> Result<Plan, Error> {
    let mut entries = Vec::new();

    for rendered in render::render(snapshot, adoption)? {
        let state = match fs::read(target.join(&rendered.path)) {
            Ok(existing) if existing == rendered.bytes => State::Same,
            Ok(_) => State::Differs,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => State::Missing,
            Err(err) => return Err(err.into()),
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Report, apply, plan};
    use crate::standard::adoption::{Adoption, CodeownersMode};
    use crate::standard::catalog::{CODEOWNERS, CONVENTIONS, POLICY};
    use crate::test_support::TempDir;
    use crate::version::snapshot::Snapshot;

    fn adoption() -> Adoption {
        Adoption {
            version: "v1.0.0".to_string(),
            repo: "acme/standards".to_string(),
            policy: true,
            status_comment: false,
            comment_author: "AiluraKitty".to_string(),
            comment_token: "AILURA_PR_COMPLIANCE_TOKEN".to_string(),
            release: "none".to_string(),
            deploy: false,
            conventions: true,
            codeowners: CodeownersMode::Keep,
        }
    }

    fn run(
        snapshot: &Snapshot,
        target: &std::path::Path,
        adoption: &Adoption,
        dry_run: bool,
        force: bool,
        stdout: &mut impl std::io::Write,
    ) -> Result<Report, crate::Error> {
        let plan = plan(snapshot, adoption, target)?;
        apply(plan, force, dry_run, stdout)
    }

    fn snapshot_with(files: &[(&str, &str)]) -> (TempDir, Snapshot) {
        let version = TempDir::new();
        for (path, content) in files {
            let destination = version.path().join(path);
            fs::create_dir_all(destination.parent().expect("parent")).expect("mkdir");
            fs::write(destination, content).expect("write");
        }
        let snapshot = Snapshot::new("acme/standards@v1.0.0", version.path().to_path_buf());
        (version, snapshot)
    }

    fn policy_workflow(status: bool, author: &str, secret: &str) -> String {
        format!(
            "jobs:\n  p:\n    steps:\n      - uses: x\n        with:\n          title-min: 15\n          enable-status-comment: {status}\n          comment-token: ${{{{ secrets.{secret} }}}}\n          comment-author: {author}\n"
        )
    }

    #[test]
    fn creates_missing_artifacts() {
        let (_version, snapshot) = snapshot_with(&[(".github/CONTRACT.yml", "contract: true\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert_eq!(report.created, 1);
        assert!(report.is_clean());
        assert_eq!(
            fs::read_to_string(repo.path().join(".github/CONTRACT.yml")).unwrap(),
            "contract: true\n"
        );
    }

    #[test]
    fn is_idempotent() {
        let (_version, snapshot) = snapshot_with(&[(".github/CONTRACT.yml", "same\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("first");
        let second = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("second");

        assert_eq!(second.created, 0);
        assert_eq!(second.unchanged, 1);
        assert!(second.is_clean());
    }

    #[test]
    fn never_overwrites_a_different_file_without_force() {
        let (_version, snapshot) = snapshot_with(&[(".github/CONTRACT.yml", "standard\n")]);
        let repo = TempDir::new();
        fs::create_dir_all(repo.path().join(".github")).expect("mkdir");
        fs::write(repo.path().join(".github/CONTRACT.yml"), "local\n").expect("write");
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert_eq!(report.conflicts, vec![".github/CONTRACT.yml".to_string()]);
        assert_eq!(
            fs::read_to_string(repo.path().join(".github/CONTRACT.yml")).unwrap(),
            "local\n",
            "a local customization must survive"
        );
    }

    #[test]
    fn an_unresolved_conflict_prevents_all_writes() {
        let (_version, snapshot) = snapshot_with(&[
            (".github/CONTRACT.yml", "new\n"),
            (".github/ISSUE_STANDARD.md", "standard\n"),
        ]);
        let repo = TempDir::new();
        let conflict = repo.path().join(".github/ISSUE_STANDARD.md");
        fs::create_dir_all(conflict.parent().unwrap()).unwrap();
        fs::write(&conflict, "local\n").unwrap();
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .unwrap();

        assert_eq!(report.conflicts, [".github/ISSUE_STANDARD.md"]);
        assert_eq!(report.created, 0);
        assert!(!repo.path().join(".github/CONTRACT.yml").exists());
        assert_eq!(fs::read_to_string(conflict).unwrap(), "local\n");
        assert!(String::from_utf8(stdout).unwrap().contains("skipped"));
    }

    #[test]
    fn a_conflicted_dry_run_still_previews_missing_artifacts() {
        let (_version, snapshot) = snapshot_with(&[
            (".github/CONTRACT.yml", "contract\n"),
            (".github/ISSUE_STANDARD.md", "upstream\n"),
        ]);
        let repo = TempDir::new();
        let conflict = repo.path().join(".github/ISSUE_STANDARD.md");
        fs::create_dir_all(conflict.parent().unwrap()).unwrap();
        fs::write(&conflict, "local\n").unwrap();
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            true,
            false,
            &mut stdout,
        )
        .unwrap();

        assert_eq!(report.created, 1);
        assert_eq!(report.conflicts, [".github/ISSUE_STANDARD.md"]);
        assert!(!repo.path().join(".github/CONTRACT.yml").exists());
        assert_eq!(fs::read(&conflict).unwrap(), b"local\n");
        assert!(
            String::from_utf8(stdout)
                .unwrap()
                .contains("  would create .github/CONTRACT.yml\n")
        );
    }

    #[test]
    fn force_overwrites_a_different_file() {
        let (_version, snapshot) = snapshot_with(&[(".github/CONTRACT.yml", "standard\n")]);
        let repo = TempDir::new();
        fs::create_dir_all(repo.path().join(".github")).expect("mkdir");
        fs::write(repo.path().join(".github/CONTRACT.yml"), "local\n").expect("write");
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            true,
            &mut stdout,
        )
        .expect("apply");

        assert_eq!(report.updated, 1);
        assert_eq!(
            fs::read_to_string(repo.path().join(".github/CONTRACT.yml")).unwrap(),
            "standard\n"
        );
    }

    #[test]
    fn a_dry_run_writes_nothing() {
        let (_version, snapshot) = snapshot_with(&[(".github/CONTRACT.yml", "x\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            true,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert_eq!(report.created, 1);
        assert!(!repo.path().join(".github").exists(), "dry run wrote files");
    }

    #[test]
    fn only_the_policy_workflow_is_installed() {
        let (_version, snapshot) = snapshot_with(&[
            (".github/CONTRACT.yml", "x\n"),
            (
                POLICY,
                &policy_workflow(true, "AiluraKitty", "AILURA_PR_COMPLIANCE_TOKEN"),
            ),
            (".github/workflows/ci.yml", "on: push\n"),
            (".github/workflows/release.yml", "on: push\n"),
        ]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert!(
            repo.path().join(POLICY).exists(),
            "the gate must be installed"
        );
        assert!(
            !repo.path().join(".github/workflows/ci.yml").exists(),
            "ci is a template, not an artifact"
        );
        assert!(
            !repo.path().join(".github/workflows/release.yml").exists(),
            "release is a template, not an artifact"
        );
    }

    #[test]
    fn the_gate_is_skipped_when_disabled() {
        let (_version, snapshot) = snapshot_with(&[(
            POLICY,
            &policy_workflow(true, "AiluraKitty", "AILURA_PR_COMPLIANCE_TOKEN"),
        )]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();
        let mut adoption = adoption();
        adoption.policy = false;

        run(&snapshot, repo.path(), &adoption, false, false, &mut stdout).expect("apply");

        assert!(!repo.path().join(POLICY).exists());
    }

    #[test]
    fn the_gate_is_patched_to_the_repository_answers() {
        let (_version, snapshot) = snapshot_with(&[(
            POLICY,
            &policy_workflow(true, "AiluraKitty", "AILURA_PR_COMPLIANCE_TOKEN"),
        )]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();
        let mut adoption = adoption();
        adoption.status_comment = true;
        adoption.comment_author = "AcmeBot".to_string();
        adoption.comment_token = "ACME_TOKEN".to_string();

        run(&snapshot, repo.path(), &adoption, false, false, &mut stdout).expect("apply");

        let text = fs::read_to_string(repo.path().join(POLICY)).unwrap();
        assert!(text.contains("enable-status-comment: true"), "{text}");
        assert!(text.contains("comment-author: AcmeBot"), "{text}");
        assert!(
            text.contains("comment-token: ${{ secrets.ACME_TOKEN }}"),
            "{text}"
        );
        assert!(!text.contains("AILURA_PR_COMPLIANCE_TOKEN"), "{text}");
        assert!(
            text.contains("title-min: 15"),
            "other inputs survive: {text}"
        );
    }

    #[test]
    fn the_status_comment_is_disabled_by_default() {
        let (_version, snapshot) = snapshot_with(&[(
            POLICY,
            &policy_workflow(true, "AiluraKitty", "AILURA_PR_COMPLIANCE_TOKEN"),
        )]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        let text = fs::read_to_string(repo.path().join(POLICY)).unwrap();
        assert!(text.contains("enable-status-comment: false"), "{text}");
    }

    #[test]
    fn a_policy_workflow_without_the_expected_keys_is_refused() {
        let (_version, snapshot) = snapshot_with(&[(
            POLICY,
            "jobs:\n  p:\n    steps:\n      - uses: x\n        with:\n          title-min: 15\n",
        )]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        let err = match run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        ) {
            Ok(_) => panic!("a changed workflow shape must not be installed silently"),
            Err(err) => err,
        };

        assert!(err.to_string().contains("enable-status-comment"), "{err}");
        assert!(!repo.path().join(POLICY).exists());
    }

    #[test]
    fn codeowners_is_never_copied_from_the_standard() {
        let (_version, snapshot) = snapshot_with(&[(CODEOWNERS, "* @SiddharthaGF\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert!(
            !repo.path().join(CODEOWNERS).exists(),
            "the source's owners must never reach another repository"
        );
    }

    #[test]
    fn codeowners_is_generated_from_the_answered_owners() {
        let (_version, snapshot) = snapshot_with(&[(CODEOWNERS, "* @SiddharthaGF\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();
        let mut adoption = adoption();
        adoption.codeowners =
            CodeownersMode::Owners(vec!["@acme/core".to_string(), "@acme/bots".to_string()]);

        run(&snapshot, repo.path(), &adoption, false, false, &mut stdout).expect("apply");

        let text = fs::read_to_string(repo.path().join(CODEOWNERS)).unwrap();
        assert!(text.contains("@acme/core @acme/bots"), "{text}");
        assert!(text.contains(".github/ISSUE_TEMPLATE/*"), "{text}");
        assert!(!text.contains("SiddharthaGF"), "{text}");
    }

    #[test]
    fn codeowners_keep_mode_leaves_the_existing_file_alone() {
        let (_version, snapshot) = snapshot_with(&[(CODEOWNERS, "* @SiddharthaGF\n")]);
        let repo = TempDir::new();
        fs::create_dir_all(repo.path().join(".github")).expect("mkdir");
        fs::write(repo.path().join(CODEOWNERS), "* @mine\n").expect("write");
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert!(report.is_clean());
        assert_eq!(
            fs::read_to_string(repo.path().join(CODEOWNERS)).unwrap(),
            "* @mine\n"
        );
    }

    #[test]
    fn conventions_are_copied_when_configured() {
        let (_version, snapshot) = snapshot_with(&[(CONVENTIONS, "# Conventions\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");
        assert!(repo.path().join(CONVENTIONS).exists());

        let repo = TempDir::new();
        let mut adoption = adoption();
        adoption.conventions = false;
        run(&snapshot, repo.path(), &adoption, false, false, &mut stdout).expect("apply");
        assert!(!repo.path().join(CONVENTIONS).exists());
    }

    #[test]
    fn a_directory_artifact_is_copied_recursively() {
        let (_version, snapshot) = snapshot_with(&[
            (".github/ISSUE_TEMPLATE/bug.yml", "name: Bug\n"),
            (
                ".github/ISSUE_TEMPLATE/config.yml",
                "blank_issues_enabled: false\n",
            ),
        ]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        let report: Report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert_eq!(report.created, 2);
        assert!(repo.path().join(".github/ISSUE_TEMPLATE/bug.yml").exists());
    }

    #[test]
    fn an_artifact_the_version_no_longer_ships_is_skipped() {
        let (_version, snapshot) = snapshot_with(&[(".github/CONTRACT.yml", "x\n")]);
        let repo = TempDir::new();
        let mut stdout = Vec::new();

        let report = run(
            &snapshot,
            repo.path(),
            &adoption(),
            false,
            false,
            &mut stdout,
        )
        .expect("apply");

        assert_eq!(report.created, 1, "only the shipped artifact is written");
    }
}
