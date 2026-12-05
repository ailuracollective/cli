use super::composition::same_name;
use crate::domain::overrides::Label;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseMismatch {
    pub remote: String,
    pub canonical: String,
}

pub fn unmanaged_label_names(remote: &[String], managed: &[Label]) -> Vec<String> {
    remote
        .iter()
        .filter(|name| !managed.iter().any(|label| same_name(&label.name, name)))
        .cloned()
        .collect()
}

pub fn case_mismatches(remote: &[String], managed: &[Label]) -> Vec<CaseMismatch> {
    let mut mismatches = Vec::new();
    for label in managed {
        if let Some(remote_name) = remote
            .iter()
            .find(|name| same_name(name, &label.name) && **name != label.name)
        {
            mismatches.push(CaseMismatch {
                remote: remote_name.clone(),
                canonical: label.name.clone(),
            });
        }
    }
    mismatches
}

use super::protection::LabelChange;

pub const MAX_REMOTE_LABELS: usize = 100_000;

pub fn parse_remote_label_names(output: &str) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    struct RemoteLabel {
        name: String,
    }

    let pages: Vec<Vec<RemoteLabel>> = serde_json::from_str(output)
        .map_err(|err| format!("invalid paginated `gh api` label response: {err}"))?;
    let count = pages.iter().map(Vec::len).sum();
    if count > MAX_REMOTE_LABELS {
        return Err(format!(
            "remote returned {count} labels, exceeding the defensive limit of {MAX_REMOTE_LABELS}"
        ));
    }
    let mut names = Vec::with_capacity(count);
    for label in pages.into_iter().flatten() {
        if label.name.trim().is_empty() {
            return Err("invalid paginated `gh api` label response: empty label name".to_string());
        }
        names.push(label.name);
    }
    Ok(names)
}

pub fn plan_changes(desired: &[Label], existing: &[Label]) -> Vec<LabelChange> {
    let mut changes = Vec::new();
    for label in desired {
        match existing.iter().find(|e| same_name(&e.name, &label.name)) {
            None => changes.push(LabelChange::Create(label.clone())),
            Some(current) if current != label => changes.push(LabelChange::Update(label.clone())),
            Some(_) => {}
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(name: &str, desc: &str) -> Label {
        Label {
            name: name.into(),
            color: "0E8A16".into(),
            description: desc.into(),
        }
    }

    #[test]
    fn plan_changes_emits_create_and_update() {
        let desired = vec![l("type:bug", "[Ailura] Bug"), l("type:new", "[Ailura] New")];
        let existing = vec![l("type:bug", "[Ailura] Old")];
        let changes = plan_changes(&desired, &existing);
        assert_eq!(changes.len(), 2);
    }
}
