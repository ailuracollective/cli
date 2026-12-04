use crate::interaction::{PromptError, Prompter};

/// Default prompter backed by `inquire`.
pub struct InquirePrompter;

impl Prompter for InquirePrompter {
    fn text(&self, question: &str, default: Option<&str>) -> Result<String, PromptError> {
        let mut q = inquire::Text::new(question);
        if let Some(d) = default {
            q = q.with_default(d);
        }
        q.prompt().map_err(map_inquire)
    }

    fn confirm(&self, question: &str, default: bool) -> Result<bool, PromptError> {
        inquire::Confirm::new(question)
            .with_default(default)
            .prompt()
            .map_err(map_inquire)
    }

    fn select(
        &self,
        question: &str,
        choices: &[&str],
        cursor: usize,
    ) -> Result<usize, PromptError> {
        let options: Vec<String> = choices.iter().map(|s| s.to_string()).collect();
        let q = inquire::Select::new(question, options).with_starting_cursor(cursor);
        let ans = q.prompt().map_err(map_inquire)?;
        choices
            .iter()
            .position(|c| *c == ans)
            .ok_or_else(|| PromptError::Other("selection not found".to_string()))
    }
}

fn map_inquire(err: inquire::error::InquireError) -> PromptError {
    match err {
        inquire::error::InquireError::OperationCanceled
        | inquire::error::InquireError::OperationInterrupted => PromptError::Cancelled,
        other => PromptError::Other(other.to_string()),
    }
}
