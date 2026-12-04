use std::io::{IsTerminal, Write};
use std::process::{Command, Stdio};

use ailura_core::{InquirePrompter, Prompter};

use crate::Error;
use ailura_versioning::snapshot::Snapshot;

/// The prompt the standard ships for the part a literal copy cannot do.
///
/// Versioned with the standard on purpose: the work it asks for is described by the
/// revision the artifacts came from, and a newer standard improves it without a release.
pub const HANDOFF: &str = "docs/agent-handoff.md";

const MISSING: &str =
    "the pinned revision ships no handoff prompt; see the installation guide for the manual steps";

const SHOW: &str = "show it in the console";
const COPY: &str = "copy it to the clipboard";
const NOTHING: &str = "do nothing";

/// What happens to the handoff prompt once the adoption is recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Delivery {
    Console,
    Clipboard,
    Nothing,
}

/// Shows, copies, or ignores the adoption's remaining work.
pub(crate) fn emit_common(
    snapshot: &Snapshot,
    request: &crate::standard::engine::CommonRequest,
    ctx: &mut crate::RunContext<'_>,
) -> Result<(), Error> {
    let delivery = match decided_by_flags_common(request) {
        Some(delivery) => delivery,
        None => ask()?,
    };

    match delivery {
        Delivery::Nothing => return Ok(()),
        Delivery::Console | Delivery::Clipboard => {}
    }

    if !snapshot.exists(HANDOFF) {
        let _ = writeln!(ctx.stderr, "{MISSING}");
        return Ok(());
    }

    let text = snapshot.read(HANDOFF)?;

    if delivery == Delivery::Clipboard {
        match copy_with(&text, writers()) {
            Ok(()) => {
                let _ = writeln!(ctx.stderr, "handoff prompt copied to the clipboard");
                return Ok(());
            }
            Err(tried) => {
                let _ = writeln!(
                    ctx.stderr,
                    "no clipboard writer ({tried}); the prompt follows"
                );
            }
        }
    }

    // Prompt content is human-facing; in JSON mode keep stdout as a single JSON result.
    if ctx.format == ailura_core::OutputFormat::Json {
        let _ = writeln!(ctx.stderr, "handoff prompt available at {HANDOFF}");
    } else {
        let _ = write!(ctx.stdout, "\n{text}");
    }
    Ok(())
}

/// A flag answers the question; only an explicit one silences the prompt.
fn decided_by_flags_common(request: &crate::standard::engine::CommonRequest) -> Option<Delivery> {
    if request.no_handoff {
        Some(Delivery::Nothing)
    } else if request.clipboard {
        Some(Delivery::Clipboard)
    } else if request.non_interactive {
        Some(Delivery::Console)
    } else {
        None
    }
}

/// Asks, unless there is no terminal to ask on.
fn ask() -> Result<Delivery, Error> {
    if !std::io::stdin().is_terminal() {
        return Ok(Delivery::Console);
    }

    let p = InquirePrompter;
    let choice = p
        .select(
            "The handoff prompt lists the work a literal copy cannot do:",
            &[SHOW, COPY, NOTHING],
            0,
        )
        .map_err(|err| match err {
            ailura_core::PromptError::Cancelled => Error::Prompt("cancelled".to_string()),
            ailura_core::PromptError::NoTerminal => Error::NoTerminal,
            ailura_core::PromptError::Other(s) => Error::Prompt(s),
        })?;

    Ok(match choice {
        1 => Delivery::Clipboard,
        2 => Delivery::Nothing,
        _ => Delivery::Console,
    })
}

type Writer = (&'static str, &'static [&'static str]);

/// Clipboard writers to try, in order. No dependency: every platform ships one.
fn writers() -> &'static [Writer] {
    if cfg!(target_os = "macos") {
        &[("pbcopy", &[] as &[&str])]
    } else if cfg!(target_os = "windows") {
        &[("clip.exe", &[] as &[&str])]
    } else {
        &[
            ("wl-copy", &[] as &[&str]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--input", "--clipboard"]),
        ]
    }
}

/// Pipes `text` into the first writer that accepts it, naming the ones that failed.
fn copy_with(text: &str, writers: &[Writer]) -> Result<(), String> {
    let mut tried = Vec::new();

    for (program, args) in writers {
        let Ok(mut child) = Command::new(program)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            tried.push(*program);
            continue;
        };

        let written = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());

        if !written {
            tried.push(*program);
            continue;
        }

        // A clipboard tool may either exit once the data is handed off (xclip,
        // xsel, pbcopy) or stay alive to keep owning the clipboard (wl-copy).
        // Waiting for an exit would therefore hang on the latter, so poll for a
        // short grace period: an early non-zero exit is a failure, while a
        // process that is still running after it is treated as success.
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        let accepted = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        break true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(_) => break false,
            }
        };

        if accepted {
            return Ok(());
        }
        tried.push(*program);
    }

    Err(tried.join(", "))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Delivery, HANDOFF, decided_by_flags_common, emit_common};
    use crate::cli::InitRequest;
    use crate::standard::engine::CommonRequest;
    use crate::test_support::TempDir;
    use ailura_versioning::snapshot::Snapshot;

    fn request() -> InitRequest {
        InitRequest {
            path: std::path::PathBuf::from("."),
            non_interactive: true,
            interactive: false,
            codeowners: Vec::new(),
            no_codeowners: false,
            policy: false,
            no_policy: false,
            status_comment: false,
            no_status_comment: false,
            comment_author: None,
            comment_token: None,
            release: false,
            no_release: false,
            deploy: false,
            no_deploy: false,
            conventions: false,
            no_conventions: false,
            dry_run: false,
            force: false,
            clipboard: false,
            no_handoff: false,
        }
    }

    fn snapshot_with_handoff(text: &str) -> (TempDir, Snapshot) {
        let temp = TempDir::new();
        let path = temp.path().join(HANDOFF);
        fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        fs::write(&path, text).expect("write");
        let snapshot = Snapshot::new("acme/standards@v1.0.0", temp.path().to_path_buf());
        (temp, snapshot)
    }

    #[test]
    fn a_flag_answers_the_question() {
        let mut request = request();
        assert_eq!(
            decided_by_flags_common(&CommonRequest::from(&request)),
            Some(Delivery::Console)
        );

        request.clipboard = true;
        assert_eq!(
            decided_by_flags_common(&CommonRequest::from(&request)),
            Some(Delivery::Clipboard)
        );

        request.no_handoff = true;
        assert_eq!(
            decided_by_flags_common(&CommonRequest::from(&request)),
            Some(Delivery::Nothing),
            "an explicit no-handoff wins over clipboard"
        );
    }

    #[test]
    fn without_a_flag_and_a_terminal_the_question_is_asked() {
        let mut request = request();
        request.non_interactive = false;

        assert_eq!(
            decided_by_flags_common(&CommonRequest::from(&request)),
            None
        );
    }

    #[test]
    fn prints_the_handoff_prompt_of_the_pinned_revision() {
        let (_temp, snapshot) = snapshot_with_handoff("# Finish the adoption\n");
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut ctx = crate::RunContext {
            stdout: &mut stdout,
            stderr: &mut stderr,
            format: ailura_core::OutputFormat::Human,
            verbose: false,
        };

        emit_common(&snapshot, &CommonRequest::from(&request()), &mut ctx).expect("emit");

        assert_eq!(
            String::from_utf8(stdout).unwrap(),
            "\n# Finish the adoption\n"
        );
    }

    #[test]
    fn a_revision_without_the_prompt_says_so_instead_of_failing() {
        let temp = TempDir::new();
        let snapshot = Snapshot::new("acme/standards@v0.1.0", temp.path().to_path_buf());
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut ctx = crate::RunContext {
            stdout: &mut stdout,
            stderr: &mut stderr,
            format: ailura_core::OutputFormat::Human,
            verbose: false,
        };

        emit_common(&snapshot, &CommonRequest::from(&request()), &mut ctx).expect("emit");

        let text = String::from_utf8(stderr).unwrap();
        assert!(text.contains("no handoff prompt"), "{text}");
    }

    #[test]
    fn no_handoff_prints_nothing() {
        let (_temp, snapshot) = snapshot_with_handoff("# Finish the adoption\n");
        let mut request = request();
        request.no_handoff = true;
        let mut stdout = Vec::new();

        let mut stderr = Vec::new();
        let mut ctx = crate::RunContext {
            stdout: &mut stdout,
            stderr: &mut stderr,
            format: ailura_core::OutputFormat::Human,
            verbose: false,
        };
        emit_common(&snapshot, &CommonRequest::from(&request), &mut ctx).expect("emit");

        assert!(stdout.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_writer_that_exits_cleanly_reports_success() {
        let writers: &[super::Writer] = &[("cat", &[] as &[&str])];

        // `cat` accepts the text and exits zero, which is what a clipboard does.
        super::copy_with("handoff\n", writers).expect("copy");
    }

    #[cfg(unix)]
    #[test]
    fn every_failed_writer_is_named() {
        let writers: &[super::Writer] = &[("ailura-no-such-writer", &[] as &[&str])];

        let err = super::copy_with("handoff\n", writers).expect_err("must fail");

        assert!(err.contains("ailura-no-such-writer"), "{err}");
    }
}
