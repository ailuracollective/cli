use ailura_core::{InquirePrompter, Prompter};

use crate::Error;
use crate::cli::SyncRequest;

pub(in crate::commands::sync) fn confirm_deletion(count: usize, repo: &str) -> Result<bool, Error> {
    let p = InquirePrompter;
    p.confirm(
        &format!("Permanently delete {count} unmanaged label(s) from {repo}?"),
        false,
    )
    .map_err(|err| match err {
        ailura_core::PromptError::Cancelled => Error::Prompt("cancelled".to_string()),
        ailura_core::PromptError::NoTerminal => Error::NoTerminal,
        ailura_core::PromptError::Other(s) => Error::Prompt(s),
    })
}

pub(in crate::commands::sync) fn confirmation_policy(
    request: &SyncRequest,
    interactive: bool,
    deletion_count: usize,
) -> Result<bool, Error> {
    if !request.delete_unmanaged || request.dry_run || request.yes || deletion_count == 0 {
        return Ok(false);
    }
    if !interactive {
        return Err(Error::DeleteConfirmationRequired);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::confirmation_policy;
    use crate::cli::SyncRequest;

    fn request() -> SyncRequest {
        SyncRequest {
            repo: None,
            dry_run: false,
            all: false,
            delete_unmanaged: false,
            yes: false,
            force: false,
            keep: Vec::new(),
            non_interactive: false,
            interactive: false,
            target: None,
            verbose: false,
        }
    }

    #[test]
    fn destructive_non_interactive_runs_require_yes_but_dry_runs_do_not() {
        let mut request = request();
        request.delete_unmanaged = true;
        assert!(confirmation_policy(&request, false, 1).is_err());
        assert!(confirmation_policy(&request, true, 1).expect("interactive asks"));
        assert!(
            !confirmation_policy(&request, false, 0).expect("empty plan needs no confirmation")
        );
        assert!(!confirmation_policy(&request, true, 0).expect("empty plan does not prompt"));

        request.yes = true;
        assert!(!confirmation_policy(&request, false, 1).expect("--yes confirms"));

        request.yes = false;
        request.dry_run = true;
        assert!(!confirmation_policy(&request, false, 1).expect("dry run is read-only"));
    }
}
