use std::io::Write;

use serde::Serialize;

use crate::Error;
use crate::RunContext;
use crate::cli::Standards;
use crate::version::resolve;
use crate::version::snapshot::{Entry, Snapshot};

/// The standard lives at this path inside the repository.
pub const STANDARD_PATH: &str = ".github";
/// New declarative standards layout.
pub const AILURA_STANDARD_PATH: &str = ".ailura/standards";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Artifact {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ListOutput {
    pub repository: String,
    pub revision: String,
    pub artifacts: Vec<Artifact>,
}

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
}

/// `standards list`: the artifacts of the standard, as stored.
pub fn list(group: &Standards, ctx: &mut RunContext<'_>) -> Result<(), Error> {
    let (snapshot, _) = snapshot(group)?;
    let out = build_list(&snapshot)?;
    match ctx.format {
        ailura_core::OutputFormat::Json => {
            let json = serde_json::to_string(&out).map_err(|e| Error::Remote(e.to_string()))?;
            writeln!(ctx.stdout, "{json}")?;
        }
        ailura_core::OutputFormat::Human | ailura_core::OutputFormat::Raw => {
            // raw not supported by list; but caller validates. Human is default.
            render_list_human(&snapshot, &out, ctx.stdout)?;
        }
    }
    Ok(())
}

/// `standards show`: one artifact, or the entries of a directory.
pub fn show(group: &Standards, path: &str, ctx: &mut RunContext<'_>) -> Result<(), Error> {
    let (snapshot, _) = snapshot(group)?;
    if ctx.format == ailura_core::OutputFormat::Raw {
        return render_show_raw(&snapshot, path, ctx.stdout);
    }
    if ctx.format == ailura_core::OutputFormat::Json {
        let out = build_show(&snapshot, path)?;
        let json = serde_json::to_string(&out).map_err(|e| Error::Remote(e.to_string()))?;
        writeln!(ctx.stdout, "{json}")?;
        return Ok(());
    }
    render_show_human(&snapshot, path, ctx.stdout)
}

fn snapshot(group: &Standards) -> Result<(Snapshot, String), Error> {
    let (transport, store) = super::compose(group.repo())?;
    resolve::snapshot(group.repo(), &group.source(), &transport, &store)
}

fn build_list(snapshot: &Snapshot) -> Result<ListOutput, Error> {
    let (repository, revision) = split_origin(snapshot.origin());
    let mut artifacts = Vec::new();
    let mut listed_any = false;
    for path in [AILURA_STANDARD_PATH, STANDARD_PATH] {
        if snapshot.is_dir(path) {
            let entries = snapshot.list(path)?;
            for entry in entries {
                artifacts.push(artifact_from_entry(&entry));
            }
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
        artifacts,
    })
}

fn render_list_human(
    snapshot: &Snapshot,
    _out: &ListOutput,
    stdout: &mut dyn Write,
) -> Result<(), Error> {
    let mut listed_any = false;
    for path in [AILURA_STANDARD_PATH, STANDARD_PATH] {
        if snapshot.is_dir(path) {
            let entries = snapshot.list(path)?;
            print_entries(snapshot.origin(), path, &entries, stdout)?;
            listed_any = true;
        }
    }
    if !listed_any {
        return Err(Error::NotFound {
            path: AILURA_STANDARD_PATH.to_string(),
        });
    }
    Ok(())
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
        });
    }
    let content = snapshot.read(path)?;
    Ok(ShowOutput {
        repository,
        revision,
        path: path.to_string(),
        kind: "file".to_string(),
        content: Some(content),
        entries: None,
    })
}

fn render_show_human(snapshot: &Snapshot, path: &str, stdout: &mut dyn Write) -> Result<(), Error> {
    if snapshot.is_dir(path) {
        let entries = snapshot.list(path)?;
        return print_entries(snapshot.origin(), path, &entries, stdout);
    }
    let content = snapshot.read(path)?;
    write!(stdout, "{content}")?;
    if !content.ends_with('\n') {
        writeln!(stdout)?;
    }
    Ok(())
}

fn render_show_raw(snapshot: &Snapshot, path: &str, stdout: &mut dyn Write) -> Result<(), Error> {
    if snapshot.is_dir(path) {
        // Raw for a directory is not meaningful; keep compatible with historical show listing.
        let entries = snapshot.list(path)?;
        return print_entries(snapshot.origin(), path, &entries, stdout);
    }
    let bytes = snapshot.read_bytes(path)?;
    stdout.write_all(&bytes)?;
    // Preserve historical normalization: show appended a newline only when missing.
    if !bytes.ends_with(b"\n") {
        stdout.write_all(b"\n")?;
    }
    Ok(())
}

fn print_entries(
    origin: &str,
    path: &str,
    entries: &[Entry],
    stdout: &mut dyn Write,
) -> Result<(), Error> {
    writeln!(stdout, "{origin}:{path}")?;
    for entry in entries {
        if entry.dir {
            writeln!(stdout, "{}/", entry.path)?;
        } else {
            writeln!(stdout, "{}  {} B", entry.path, entry.size)?;
        }
    }
    Ok(())
}

fn artifact_from_entry(entry: &Entry) -> Artifact {
    Artifact {
        path: if entry.dir {
            format!("{}/", entry.path)
        } else {
            entry.path.clone()
        },
        kind: if entry.dir { "directory" } else { "file" }.to_string(),
        size: if entry.dir { None } else { Some(entry.size) },
    }
}

fn split_origin(origin: &str) -> (String, String) {
    if let Some((repo, rev)) = origin.rsplit_once('@') {
        (repo.to_string(), rev.to_string())
    } else {
        (origin.to_string(), String::new())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{build_list, build_show, render_list_human, render_show_human};
    use crate::test_support::TempDir;
    use crate::version::snapshot::Snapshot;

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
    fn list_prints_the_standard_directory() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();
        let out = build_list(&snapshot).expect("list");
        render_list_human(&snapshot, &out, &mut stdout).expect("render");

        let text = String::from_utf8(stdout).unwrap();
        assert!(
            text.contains("acme/standards@v9.9.9:.github"),
            "the header must name the version being read: {text}"
        );
        assert!(text.contains(".github/labels.yml"), "{text}");
        assert!(
            text.contains(".github/ISSUE_TEMPLATE/"),
            "directories are marked with a trailing slash: {text}"
        );
        assert!(
            !text.contains("CODEOWNERS"),
            "only the standard directory belongs here: {text}"
        );
    }

    #[test]
    fn show_prints_file_content_verbatim() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        render_show_human(&snapshot, ".github/labels.yml", &mut stdout).expect("show");

        assert_eq!(String::from_utf8(stdout).unwrap(), "- name: bug\n");
    }

    #[test]
    fn show_appends_a_newline_only_when_missing() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        render_show_human(&snapshot, "CODEOWNERS", &mut stdout).expect("show");

        assert_eq!(String::from_utf8(stdout).unwrap(), "* @acme\n");
    }

    #[test]
    fn show_lists_a_directory() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        render_show_human(&snapshot, ".github/ISSUE_TEMPLATE", &mut stdout).expect("show");

        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains(".github/ISSUE_TEMPLATE/bug.yml"), "{text}");
    }

    #[test]
    fn a_missing_path_surfaces_the_error() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        let err = render_show_human(&snapshot, ".github/nope.yml", &mut stdout)
            .expect_err("must not resolve");

        assert_eq!(err.to_string(), "not found on the remote: .github/nope.yml");
        assert!(stdout.is_empty());
    }

    #[test]
    fn json_list_has_typed_shape() {
        let (_temp, snapshot) = snapshot();
        let out = build_list(&snapshot).expect("list");
        assert_eq!(out.repository, "acme/standards");
        assert_eq!(out.revision, "v9.9.9");
        assert!(out.artifacts.iter().any(|a| a.path == ".github/labels.yml"));
    }

    #[test]
    fn json_show_file_has_content() {
        let (_temp, snapshot) = snapshot();
        let out = build_show(&snapshot, ".github/labels.yml").expect("show");
        assert_eq!(out.kind, "file");
        assert_eq!(out.content.as_deref(), Some("- name: bug\n"));
    }

    #[test]
    fn raw_show_preserves_bytes_and_missing_newline_normalization() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();
        super::render_show_raw(&snapshot, "CODEOWNERS", &mut stdout).expect("raw");
        assert_eq!(stdout, b"* @acme\n");

        let mut stdout2 = Vec::new();
        super::render_show_raw(&snapshot, ".github/labels.yml", &mut stdout2).expect("raw");
        assert_eq!(stdout2, b"- name: bug\n");
    }
}
