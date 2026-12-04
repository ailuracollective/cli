use std::io::Write;

use crate::Error;
use crate::cli::Standards;
use crate::version::resolve;
use crate::version::snapshot::{Entry, Snapshot};

/// The standard lives at this path inside the repository.
pub const STANDARD_PATH: &str = ".github";
/// New declarative standards layout.
pub const AILURA_STANDARD_PATH: &str = ".ailura/standards";

/// `standards list`: the artifacts of the standard, as stored.
pub fn list(group: &Standards, stdout: &mut impl Write) -> Result<(), Error> {
    let (snapshot, _) = snapshot(group)?;
    render_list(&snapshot, stdout)
}

/// `standards show`: one artifact, or the entries of a directory.
pub fn show(group: &Standards, path: &str, stdout: &mut impl Write) -> Result<(), Error> {
    let (snapshot, _) = snapshot(group)?;
    render_show(&snapshot, path, stdout)
}

fn snapshot(group: &Standards) -> Result<(Snapshot, String), Error> {
    let (transport, store) = super::compose(group.repo())?;
    resolve::snapshot(group.repo(), &group.source(), &transport, &store)
}

fn render_list(snapshot: &Snapshot, stdout: &mut impl Write) -> Result<(), Error> {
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

fn render_show(snapshot: &Snapshot, path: &str, stdout: &mut impl Write) -> Result<(), Error> {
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

fn print_entries(
    origin: &str,
    path: &str,
    entries: &[Entry],
    stdout: &mut impl Write,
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{render_list, render_show};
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

        render_list(&snapshot, &mut stdout).expect("list");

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

        render_show(&snapshot, ".github/labels.yml", &mut stdout).expect("show");

        assert_eq!(String::from_utf8(stdout).unwrap(), "- name: bug\n");
    }

    #[test]
    fn show_appends_a_newline_only_when_missing() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        render_show(&snapshot, "CODEOWNERS", &mut stdout).expect("show");

        assert_eq!(String::from_utf8(stdout).unwrap(), "* @acme\n");
    }

    #[test]
    fn show_lists_a_directory() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        render_show(&snapshot, ".github/ISSUE_TEMPLATE", &mut stdout).expect("show");

        let text = String::from_utf8(stdout).unwrap();
        assert!(text.contains(".github/ISSUE_TEMPLATE/bug.yml"), "{text}");
    }

    #[test]
    fn a_missing_path_surfaces_the_error() {
        let (_temp, snapshot) = snapshot();
        let mut stdout = Vec::new();

        let err =
            render_show(&snapshot, ".github/nope.yml", &mut stdout).expect_err("must not resolve");

        assert_eq!(err.to_string(), "not found on the remote: .github/nope.yml");
        assert!(stdout.is_empty());
    }
}
