use std::io::Write;

use crate::Error;
use crate::application::labels::{DeleteReport, SyncAction, SyncReport};

pub(in crate::commands::sync) fn print_sync_details(
    stdout: &mut (impl Write + ?Sized),
    report: &SyncReport,
    verbose: bool,
) -> Result<(), Error> {
    if verbose {
        for label in &report.synced {
            let action = match label.action {
                SyncAction::Created => "created",
                SyncAction::Updated => "updated",
            };
            writeln!(stdout, "  {action} {}", label.name)?;
        }
    }
    for failure in &report.failed {
        writeln!(
            stdout,
            "  failed to sync {}: {}{}",
            failure.name,
            failure.reason,
            if failure.systemic {
                " (systemic; remaining syncs skipped)"
            } else {
                ""
            }
        )?;
    }
    Ok(())
}

pub(in crate::commands::sync) fn print_delete_details(
    stdout: &mut (impl Write + ?Sized),
    report: &DeleteReport,
    verbose: bool,
) -> Result<(), Error> {
    if verbose {
        for name in &report.deleted {
            writeln!(stdout, "  permanently deleted {name}")?;
        }
    }
    for failure in &report.failed {
        writeln!(
            stdout,
            "  failed to delete {}: {}{}",
            failure.name,
            failure.reason,
            if failure.systemic {
                " (systemic; remaining deletions skipped)"
            } else {
                ""
            }
        )?;
    }
    Ok(())
}
