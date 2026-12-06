use std::io::{self, Write};

use cli_core::{
    Command, CommandContext, CommandError, CommandMetadata, CommandResult, RenderOutput,
};

use crate::application::pr_checks::{CheckGateway, CheckReport, verify};

#[derive(Debug, clap::Args)]
pub struct CheckInput {
    #[arg(long = "target-repo", value_name = "OWNER/REPO")]
    repo: String,
    #[arg(long)]
    pr: u64,
}

pub struct PrChecks(pub Box<dyn CheckGateway>);

impl RenderOutput for CheckReport {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "PR head: {}", self.sha)?;
        for check in &self.checks {
            writeln!(stdout, "{}: {}", check.name, check.state)?;
        }
        Ok(())
    }
}

impl Command for PrChecks {
    type Input = CheckInput;
    type Output = CheckReport;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new(
            "pr-checks",
            "Verify all required GitHub checks on the current PR head.",
        )
    }

    fn execute(
        &self,
        input: CheckInput,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<CheckReport> {
        let source = self
            .0
            .source(&input.repo, input.pr)
            .map_err(CommandError::invalid_usage)?;
        let report = verify(source.as_ref())
            .map_err(|e| CommandError::runtime("pr_checks_unverified", e))?;
        if report.ok {
            Ok(report)
        } else {
            let diagnostics = report
                .checks
                .iter()
                .map(|c| format!("{}: {}", c.name, c.state))
                .collect();
            let document = serde_json::to_value(&report)
                .map_err(|e| CommandError::runtime("serialization_error", e.to_string()))?;
            Err(CommandError::runtime(
                "pr_checks_not_green",
                format!("Required checks are not green for {}", report.sha),
            )
            .with_details(document, diagnostics))
        }
    }
}
