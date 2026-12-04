use std::io::{self, Write};

use serde::Serialize;

use crate::Error;
use crate::cli::ScopeArgs;
use crate::commands::shared::{Artifact, artifact_from_entry, snapshot_from_scope, split_origin};
use ailura_versioning::snapshot::Snapshot;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ShowOutput {
    pub repository: String,
    pub revision: String,
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<Artifact>>,
    /// Raw bytes for raw rendering (not serialized).
    #[serde(skip)]
    pub raw_bytes: Option<Vec<u8>>,
}

impl ailura_core::output::RenderOutput for ShowOutput {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        if let Some(entries) = &self.entries {
            writeln!(
                stdout,
                "{}@{}:{}",
                self.repository, self.revision, self.path
            )?;
            for entry in entries {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path)?;
                } else {
                    let p = entry.path.trim_end_matches('/');
                    writeln!(stdout, "{}  {} B", p, entry.size.unwrap_or(0))?;
                }
            }
            return Ok(());
        }
        if let Some(content) = &self.content {
            write!(stdout, "{content}")?;
            if !content.ends_with('\n') {
                writeln!(stdout)?;
            }
        }
        Ok(())
    }

    fn render_raw(&self, stdout: &mut dyn Write) -> ailura_core::CommandResult<()> {
        if let Some(entries) = &self.entries {
            writeln!(
                stdout,
                "{}@{}:{}",
                self.repository, self.revision, self.path
            )
            .map_err(ailura_core::CommandError::from)?;
            for entry in entries {
                if entry.kind == "directory" {
                    writeln!(stdout, "{}", entry.path).map_err(ailura_core::CommandError::from)?;
                } else {
                    let p = entry.path.trim_end_matches('/');
                    writeln!(stdout, "{}  {} B", p, entry.size.unwrap_or(0))
                        .map_err(ailura_core::CommandError::from)?;
                }
            }
            return Ok(());
        }
        if let Some(bytes) = &self.raw_bytes {
            stdout
                .write_all(bytes)
                .map_err(ailura_core::CommandError::from)?;
            if !bytes.ends_with(b"\n") {
                stdout
                    .write_all(b"\n")
                    .map_err(ailura_core::CommandError::from)?;
            }
            return Ok(());
        }
        if let Some(content) = &self.content {
            stdout
                .write_all(content.as_bytes())
                .map_err(ailura_core::CommandError::from)?;
            if !content.ends_with('\n') {
                stdout
                    .write_all(b"\n")
                    .map_err(ailura_core::CommandError::from)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, clap::Args)]
pub struct ShowInput {
    #[command(flatten)]
    pub scope: ScopeArgs,
    /// Path inside the repository, for example `.github/labels.yml`.
    pub path: String,
}

pub struct Show;

impl ailura_core::Command for Show {
    type Input = ShowInput;
    type Output = ShowOutput;

    fn metadata() -> ailura_core::CommandMetadata {
        ailura_core::CommandMetadata::new(
            "show",
            "Print one artifact from the remote. A directory lists its entries.",
        )
        .with_aliases(&["sh"])
    }

    fn supported_formats() -> &'static [ailura_core::OutputFormat] {
        &[
            ailura_core::OutputFormat::Human,
            ailura_core::OutputFormat::Json,
            ailura_core::OutputFormat::Raw,
        ]
    }

    fn execute(
        &self,
        input: Self::Input,
        _ctx: &mut ailura_core::CommandContext<'_>,
    ) -> ailura_core::CommandResult<Self::Output> {
        let (snapshot, _) = snapshot_from_scope(&input.scope).map_err(|e| e.to_command_error())?;
        build_show(&snapshot, &input.path).map_err(|e| e.to_command_error())
    }
}

fn build_show(snapshot: &Snapshot, path: &str) -> Result<ShowOutput, Error> {
    let (repository, revision) = split_origin(snapshot.origin());
    if snapshot.is_dir(path) {
        let entries = snapshot.list(path)?;
        return Ok(ShowOutput {
            repository,
            revision,
            path: path.to_string(),
            kind: "directory".to_string(),
            content: None,
            entries: Some(entries.iter().map(artifact_from_entry).collect()),
            raw_bytes: None,
        });
    }
    let bytes = snapshot.read_bytes(path)?;
    let content = String::from_utf8(bytes.clone()).map_err(|_| Error::NotText {
        path: path.to_string(),
    })?;
    Ok(ShowOutput {
        repository,
        revision,
        path: path.to_string(),
        kind: "file".to_string(),
        content: Some(content),
        entries: None,
        raw_bytes: Some(bytes),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ailura_core::output::RenderOutput;

    use super::build_show;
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
    fn show_file_renders_human_content() {
        let (_temp, snapshot) = snapshot();
        let out = build_show(&snapshot, ".github/labels.yml").expect("show");
        let mut stdout = Vec::new();
        out.render_human(&mut stdout).expect("render");
        assert_eq!(String::from_utf8(stdout).unwrap(), "- name: bug\n");
    }

    #[test]
    fn show_appends_newline_when_missing() {
        let (_temp, snapshot) = snapshot();
        let out = build_show(&snapshot, "CODEOWNERS").expect("show");
        let mut stdout = Vec::new();
        out.render_human(&mut stdout).expect("render");
        assert_eq!(String::from_utf8(stdout).unwrap(), "* @acme\n");
    }

    #[test]
    fn show_lists_directory() {
        let (_temp, snapshot) = snapshot();
        let out = build_show(&snapshot, ".github/ISSUE_TEMPLATE").expect("show");
        let mut stdout = Vec::new();
        out.render_human(&mut stdout).expect("render");
        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains(".github/ISSUE_TEMPLATE/bug.yml"), "{text}");
    }

    #[test]
    fn missing_path_errors() {
        let (_temp, snapshot) = snapshot();
        let err = build_show(&snapshot, ".github/nope.yml").expect_err("must not resolve");
        assert_eq!(err.to_string(), "not found on the remote: .github/nope.yml");
    }

    #[test]
    fn json_shape_has_content() {
        let (_temp, snapshot) = snapshot();
        let out = build_show(&snapshot, ".github/labels.yml").expect("show");
        assert_eq!(out.kind, "file");
        assert_eq!(out.content.as_deref(), Some("- name: bug\n"));
    }

    #[test]
    fn raw_preserves_bytes_and_newline_normalization() {
        let (_temp, snapshot) = snapshot();
        let out = build_show(&snapshot, "CODEOWNERS").expect("show");
        let mut stdout = Vec::new();
        out.render_raw(&mut stdout).expect("raw");
        assert_eq!(stdout, b"* @acme\n");

        let out2 = build_show(&snapshot, ".github/labels.yml").expect("show");
        let mut stdout2 = Vec::new();
        out2.render_raw(&mut stdout2).expect("raw");
        assert_eq!(stdout2, b"- name: bug\n");
    }
}
