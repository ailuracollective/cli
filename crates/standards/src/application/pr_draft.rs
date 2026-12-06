use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub struct Request {
    pub repo: String,
    pub issue: u64,
    pub base: String,
    pub head: String,
    pub head_sha: String,
    pub title: String,
    pub body_file: PathBuf,
    pub actions_dir: PathBuf,
    pub apply: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Finding {
    pub id: String,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Deserialize)]
pub struct Preflight {
    pub schema_version: u32,
    pub ok: bool,
    pub checks: Vec<Finding>,
}

#[derive(Debug)]
pub struct Draft {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
    pub head_sha: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct DraftReport {
    pub ok: bool,
    pub disposition: &'static str,
    pub pr_url: Option<String>,
    pub findings: Vec<Finding>,
}

pub struct Destination {
    pub approval_label: String,
    pub allowed_labels: Vec<String>,
    pub issue_labels: Vec<String>,
    pub issue_open: bool,
    pub issue_type_label: String,
    pub base_sha: String,
    pub head_sha: String,
}

pub trait DraftGateway: Send + Sync {
    fn destination(&self, input: &Request) -> Result<Destination, String>;
    fn read_body(&self, input: &Request) -> Result<String, String>;
    fn preflight(
        &self,
        input: &Request,
        destination: &Destination,
        body: &str,
    ) -> Result<Preflight, String>;
    fn find(&self, input: &Request) -> Result<Option<Draft>, String>;
    fn create(&self, input: &Request, body: &str) -> Result<Draft, String>;
    fn label(&self, input: &Request, number: u64, label: &str) -> Result<(), String>;
    fn reload(&self, input: &Request, number: u64) -> Result<Draft, String>;
}

fn blocking(code: &'static str, reason: impl Into<String>, pr_url: Option<String>) -> DraftReport {
    DraftReport {
        disposition: code,
        pr_url,
        findings: vec![Finding {
            id: code.into(),
            status: "blocked".into(),
            message: reason.into(),
        }],
        ..Default::default()
    }
}

fn safe(draft: &Draft, input: &Request, body: &str) -> bool {
    draft.draft
        && draft.title == input.title
        && draft.body == body
        && draft.head_sha == input.head_sha
}

pub(crate) fn approved(p: &Destination) -> bool {
    p.issue_open
        && p.issue_labels
            .iter()
            .any(|label| label.eq_ignore_ascii_case(&p.approval_label))
        && !p.issue_labels.iter().any(|l| {
            matches!(
                l.to_ascii_lowercase().as_str(),
                "status:needs-review"
                    | "status/needs-review"
                    | "status:blocked"
                    | "status/blocked"
                    | "status:waiting"
                    | "status/waiting"
            )
        })
}

fn has_exact_type(draft: &Draft, destination: &Destination) -> bool {
    let mut labels = draft.labels.iter().filter(|label| {
        destination
            .allowed_labels
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(label))
    });
    labels
        .next()
        .is_some_and(|label| label.eq_ignore_ascii_case(&destination.issue_type_label))
        && labels.next().is_none()
}

pub fn deliver(gateway: &dyn DraftGateway, input: &Request) -> Result<DraftReport, String> {
    let destination = gateway.destination(input)?;
    if !approved(&destination) {
        return Ok(blocking(
            "maintainer_approval_required",
            format!(
                "Issue #{} must be open and carry {} without a conflicting status. Stop before work; ask a maintainer.",
                input.issue, destination.approval_label
            ),
            None,
        ));
    }
    if input.head_sha != destination.head_sha {
        return Ok(blocking(
            "stale_head",
            "The exact remote head does not match the requested SHA.",
            None,
        ));
    }

    let body = gateway.read_body(input)?;
    let check = gateway.preflight(input, &destination, &body)?;
    if check.schema_version != 1 || check.checks.is_empty() {
        return Err("The trusted policy returned an unsupported or empty preflight result.".into());
    }
    let mut findings = check.checks;
    // Additionally tie the request's numeric issue to the intended PR: the policy
    // alone may validate a different but approved closing reference in the body.
    let closing = format!("Closes #{}", input.issue);
    if !body.lines().any(|line| line.trim() == closing) {
        findings.push(Finding {
            id: "requested-issue".into(),
            status: "fail".into(),
            message: format!("Use {closing} on a line of its own for this delivery."),
        });
    }
    let green = check.ok
        && findings.iter().any(|f| f.status == "pass")
        && findings
            .iter()
            .all(|f| matches!(f.status.as_str(), "pass" | "disabled"));
    if !green || !input.apply {
        return Ok(DraftReport {
            ok: green,
            disposition: if green {
                "preflight_passed"
            } else {
                "preflight_failed"
            },
            pr_url: None,
            findings,
        });
    }

    let current = gateway.destination(input)?;
    if !approved(&current)
        || current.base_sha != destination.base_sha
        || current.head_sha != destination.head_sha
        || current.issue_type_label != destination.issue_type_label
        || current.approval_label != destination.approval_label
        || current.allowed_labels != destination.allowed_labels
    {
        return Ok(blocking(
            "destination_changed",
            "Issue approval, policy, base or head changed after preflight; re-run before writing.",
            None,
        ));
    }

    let draft = if let Some(draft) = gateway.find(input)? {
        draft
    } else {
        match gateway.create(input, &body) {
            Ok(created) => created,
            Err(error) => {
                if let Some(existing) = gateway.find(input)? {
                    existing
                } else {
                    return Err(error);
                }
            }
        }
    };

    if !safe(&draft, input, &body) {
        return Ok(blocking(
            "draft_mismatch",
            "An existing PR is not a matching draft or its revision changed. No label was applied.",
            Some(draft.url),
        ));
    }
    if !has_exact_type(&draft, &destination) {
        if draft.labels.iter().any(|l| {
            destination
                .allowed_labels
                .iter()
                .any(|a| a.eq_ignore_ascii_case(l))
        }) {
            return Ok(blocking(
                "label_conflict",
                "Draft already has a conflicting type label. Reconcile it without overwriting other labels.",
                Some(draft.url),
            ));
        }
        if let Err(reason) = gateway.label(input, draft.number, &destination.issue_type_label) {
            return Ok(blocking("label_write_failed", reason, Some(draft.url)));
        }
    }
    let verified = match gateway.reload(input, draft.number) {
        Ok(pr) => pr,
        Err(reason) => return Ok(blocking("draft_unverified", reason, Some(draft.url))),
    };
    if !safe(&verified, input, &body) || !has_exact_type(&verified, &destination) {
        return Ok(blocking(
            "draft_unverified",
            "GitHub did not return the proposed head, title, body and single type label. No review was requested.",
            Some(draft.url),
        ));
    }
    Ok(DraftReport {
        ok: true,
        disposition: "draft_verified",
        pr_url: Some(verified.url),
        findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fixture {
        ready: bool,
        reject_label: bool,
        wrong_head: bool,
        changed_remote: bool,
        draft: Mutex<bool>,
        labels: Mutex<Vec<String>>,
        actions: Mutex<Vec<&'static str>>,
    }
    impl Fixture {
        fn record(&self, action: &'static str) {
            self.actions.lock().unwrap().push(action);
        }
        fn pr(&self, input: &Request) -> Draft {
            Draft {
                number: 12,
                url: "https://github.com/test/repo/pull/12".into(),
                title: input.title.clone(),
                body: "Closes #1".into(),
                draft: true,
                head_sha: if self.changed_remote {
                    "updated".into()
                } else {
                    input.head_sha.clone()
                },
                labels: self.labels.lock().unwrap().clone(),
            }
        }
    }
    impl DraftGateway for Fixture {
        fn destination(&self, req: &Request) -> Result<Destination, String> {
            self.record("destination");
            Ok(Destination {
                approval_label: "status:ready".into(),
                allowed_labels: vec!["type:task".into(), "type:bug".into()],
                issue_labels: if self.ready {
                    vec!["status:ready".into()]
                } else {
                    vec!["status:needs-review".into()]
                },
                issue_open: true,
                issue_type_label: "type:task".into(),
                base_sha: "base".into(),
                head_sha: if self.wrong_head {
                    "new".into()
                } else {
                    req.head_sha.clone()
                },
            })
        }
        fn read_body(&self, _: &Request) -> Result<String, String> {
            self.record("body");
            Ok("Closes #1".into())
        }
        fn preflight(&self, _: &Request, _: &Destination, _: &str) -> Result<Preflight, String> {
            self.record("preflight");
            Ok(Preflight {
                schema_version: 1,
                ok: true,
                checks: vec![Finding {
                    id: "shared".into(),
                    status: "pass".into(),
                    message: "ok".into(),
                }],
            })
        }
        fn find(&self, req: &Request) -> Result<Option<Draft>, String> {
            self.record("find");
            Ok((*self.draft.lock().unwrap()).then(|| self.pr(req)))
        }
        fn create(&self, req: &Request, _: &str) -> Result<Draft, String> {
            self.record("create");
            *self.draft.lock().unwrap() = true;
            Ok(self.pr(req))
        }
        fn label(&self, _: &Request, _: u64, label: &str) -> Result<(), String> {
            self.record("label");
            if self.reject_label {
                return Err("Permission denied".into());
            }
            self.labels.lock().unwrap().push(label.into());
            Ok(())
        }
        fn reload(&self, req: &Request, _: u64) -> Result<Draft, String> {
            self.record("reload");
            Ok(self.pr(req))
        }
    }
    fn request(apply: bool) -> Request {
        Request {
            repo: "test/repo".into(),
            issue: 1,
            base: "main".into(),
            head: "topic".into(),
            head_sha: "head".into(),
            title: "feat: verify draft".into(),
            body_file: "body.md".into(),
            actions_dir: ".".into(),
            apply,
        }
    }
    #[test]
    fn unapproved_or_stale_stops_before_reading_body() {
        for (ready, wrong_head, result) in [
            (false, false, "maintainer_approval_required"),
            (true, true, "stale_head"),
        ] {
            let f = Fixture {
                ready,
                wrong_head,
                ..Fixture::default()
            };
            assert_eq!(deliver(&f, &request(true)).unwrap().disposition, result);
            assert_eq!(*f.actions.lock().unwrap(), vec!["destination"]);
        }
    }
    #[test]
    fn preview_has_no_mutation_and_retry_reuses_draft() {
        let f = Fixture {
            ready: true,
            ..Fixture::default()
        };
        assert_eq!(
            deliver(&f, &request(false)).unwrap().disposition,
            "preflight_passed"
        );
        assert!(!*f.draft.lock().unwrap());
        assert_eq!(
            deliver(&f, &request(true)).unwrap().disposition,
            "draft_verified"
        );
        assert_eq!(
            deliver(&f, &request(true)).unwrap().disposition,
            "draft_verified"
        );
        assert_eq!(
            f.actions
                .lock()
                .unwrap()
                .iter()
                .filter(|x| **x == "create")
                .count(),
            1
        );
    }
    #[test]
    fn label_permission_and_remote_mismatch_are_distinct() {
        let f = Fixture {
            ready: true,
            reject_label: true,
            ..Fixture::default()
        };
        assert_eq!(
            deliver(&f, &request(true)).unwrap().disposition,
            "label_write_failed"
        );
        assert!(*f.draft.lock().unwrap());
        let f = Fixture {
            ready: true,
            changed_remote: true,
            ..Fixture::default()
        };
        assert_eq!(
            deliver(&f, &request(true)).unwrap().disposition,
            "draft_mismatch"
        );
        assert!(!f.actions.lock().unwrap().contains(&"label"));
    }
}
