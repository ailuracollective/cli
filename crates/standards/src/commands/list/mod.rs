use std::io::{self, Write};

use serde::Serialize;

use crate::Error;
use crate::cli::ScopeArgs;
use crate::commands::shared::{
    AILURA_STANDARD_PATH, Artifact, STANDARD_PATH, artifact_from_entry, snapshot_from_scope,
    split_origin,
};
use ailura_versioning::snapshot::Snapshot;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListRoot {
    pub path: String,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListOutput {
    pub repository: String,
    pub revision: String,
    pub roots: Vec<ListRoot>,
}

impl ailura_core::output::RenderOutput for ListOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        let origin = format!("{}@{}", self.repository, self.revision);
        for root in &self.roots {
            writeln!(stdout, "{origin}:{}", root.path)?;
            for entry in &root.artifacts {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path)?;
                } else {
                    let p = entry.path.trim_end_matches('/');
                    writeln!(stdout, "{}  {} B", p, entry.size.unwrap_or(0))?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, clap::Args)]
pub struct ListInput {
    #[command(flatten)]
    pub scope: ScopeArgs,
}

pub struct List;

impl ailura_core::Command for List {
    type Input = ListInput;
    type Output = ListOutput;

    fn metadata() -> ailura_core::CommandMetadata {
        ailura_core::CommandMetadata::new(
            "list",
            "List the artifacts of the standard as they exist in that version.",
        )
        .with_aliases(&["ls"])
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut ailura_core::CommandContext<'_>,
    ) -> ailura_core::CommandResult<Self::Output> {
        let (snapshot, _) = snapshot_from_scope(&input.scope).map_err(|e| e.to_command_error())?;
        build_list(&snapshot).map_err(|e| e.to_command_error())
    }
}

fn build_list(snapshot: &Snapshot) -> Result<ListOutput, Error> {
    let (repository, revision) = split_origin(snapshot.origin());
    let mut roots = Vec::new();
    let mut listed_any = false;
    for path in [AILURA_STANDARD_PATH, STANDARD_PATH] {
        if snapshot.is_dir(path) {
            let entries = snapshot.list(path)?;
            roots.push(ListRoot {
                path: path.to_string(),
                artifacts: entries.iter().map(artifact_from_entry).collect(),
            });
            listed_any = true;
        }
    }
    if !listed_any {
        return Err(Error::NotFound {
            path: AILURA_STANDARD_PATH.to_string(),
        });
    }
    Ok(ListOutput {
        repository,
        revision,
        roots,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::build_list;
    use crate::test_support::TempDir;
    use ailura_versioning::snapshot::Snapshot;

    fn snapshot() -> (TempDir, Snapshot) {
        let temp = TempDir::new();
        fs::create_dir_all(temp.path().join(".github/ISSUE_TEMPLATE")).expect("mkdir");
        fs::write(temp.path().join(".github/labels.yml"), "- name: bug\n").expect("write");
        fs::write(
            temp.path().join(".github/ISSUE_TEMPLATE/bug.yml"),
            "name: Bug\n",
        )
        .expect("write");
        fs::write(temp.path().join("CODEOWNERS"), "* @acme").expect("write");

        let snapshot = Snapshot::new("acme/standards@v9.9.9", temp.path().to_path_buf());
        (temp, snapshot)
    }

    #[test]
    fn list_builds_structured_output() {
        let (_temp, snapshot) = snapshot();
        let out = build_list(&snapshot).expect("list");
        assert_eq!(out.repository, "acme/standards");
        assert_eq!(out.revision, "v9.9.9");
        assert!(
            out.roots
                .iter()
                .flat_map(|r| r.artifacts.iter())
                .any(|a| a.path == ".github/labels.yml")
        );
    }

    #[test]
    fn list_human_renders_origin_and_entries() {
        use ailura_core::output::RenderOutput;
        let (_temp, snapshot) = snapshot();
        let out = build_list(&snapshot).expect("list");
        let mut stdout = Vec::new();
        out.render_human(&mut stdout).expect("render");
        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains("acme/standards@v9.9.9:.github"), "{text}");
        assert!(text.contains(".github/labels.yml"), "{text}");
        assert!(text.contains(".github/ISSUE_TEMPLATE/"), "{text}");
        assert!(!text.contains("CODEOWNERS"), "{text}");
    }
}
