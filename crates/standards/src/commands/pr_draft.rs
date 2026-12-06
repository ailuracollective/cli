use std::io::{self, Write};

use cli_core::{
    Command, CommandContext, CommandError, CommandMetadata, CommandResult, RenderOutput,
};

use crate::application::pr_draft::{DraftGateway, DraftReport, Request, deliver};

#[derive(Debug, clap::Args)]
pub struct DraftInput {
    #[arg(long = "target-repo", value_name = "OWNER/REPO")]
    repo: String,
    #[arg(long)]
    issue: u64,
    #[arg(long)]
    base: String,
    #[arg(long)]
    head: String,
    #[arg(long)]
    head_sha: String,
    #[arg(long)]
    title: String,
    #[arg(long)]
    body_file: std::path::PathBuf,
    #[arg(long)]
    actions_dir: std::path::PathBuf,
    #[arg(long, help = "Create or resume the draft after read-only preflight")]
    apply: bool,
}

pub struct PrDraft(pub Box<dyn DraftGateway>);

impl RenderOutput for DraftReport {
    fn render_human(&self, stdout: &mut dyn Write) -> io::Result<()> {
        writeln!(stdout, "{}", self.disposition)?;
        if let Some(url) = &self.pr_url {
            writeln!(stdout, "{url}")?;
        }
        for c in &self.findings {
            writeln!(stdout, "{} {}: {}", c.status, c.id, c.message)?;
        }
        Ok(())
    }
}

impl Command for PrDraft {
    type Input = DraftInput;
    type Output = DraftReport;

    fn metadata() -> CommandMetadata {
        CommandMetadata::new(
            "pr-draft",
            "Preflight and optionally publish an idempotent PR draft.",
        )
    }

    fn execute(
        &self,
        input: DraftInput,
        _ctx: &mut CommandContext<'_>,
    ) -> CommandResult<DraftReport> {
        let request = Request {
            repo: input.repo,
            issue: input.issue,
            base: input.base,
            head: input.head,
            head_sha: input.head_sha,
            title: input.title,
            body_file: input.body_file,
            actions_dir: input.actions_dir,
            apply: input.apply,
        };
        let result = deliver(self.0.as_ref(), &request)
            .map_err(|e| CommandError::runtime("pr_draft_unavailable", e))?;
        if result.ok {
            return Ok(result);
        }
        let mut diagnostics: Vec<_> = result
            .findings
            .iter()
            .map(|c| format!("{} {}: {}", c.status, c.id, c.message))
            .collect();
        if let Some(url) = &result.pr_url {
            diagnostics.push(url.clone());
        }
        let doc = serde_json::to_value(&result)
            .map_err(|e| CommandError::runtime("serialization_error", e.to_string()))?;
        Err(
            CommandError::runtime(result.disposition, "Pull request delivery is blocked.")
                .with_details(doc, diagnostics),
        )
    }
}
