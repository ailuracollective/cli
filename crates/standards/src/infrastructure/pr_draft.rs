use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::{Value, json};
use serde_yaml_ng::Value as Yaml;

use crate::application::pr_draft::{Destination, Draft, DraftGateway, Preflight, Request};

pub struct GhDraftGateway;

fn text<'a>(v: &'a Value, field: &str) -> Result<&'a str, String> {
    v[field]
        .as_str()
        .ok_or_else(|| format!("Missing GitHub field: {field}"))
}

fn labels(v: &Value) -> Result<Vec<String>, String> {
    v["labels"]
        .as_array()
        .ok_or("GitHub did not return labels.")?
        .iter()
        .map(|label| Ok(text(label, "name")?.to_owned()))
        .collect()
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn valid_repo(s: &str) -> bool {
    let parts: Vec<_> = s.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && *p != "."
                && *p != ".."
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

fn valid_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn api(method: &str, endpoint: &str, data: Option<&Value>, raw: bool) -> Result<Vec<u8>, String> {
    let mut command = Command::new("gh");
    command
        .args([
            "api",
            "--hostname",
            "github.com",
            "--method",
            method,
            endpoint,
        ])
        .env("GH_PROMPT_DISABLED", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if raw {
        command.args(["-H", "Accept: application/vnd.github.raw+json"]);
    }
    if data.is_some() {
        command.args(["--input", "-"]).stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut process = command
        .spawn()
        .map_err(|e| format!("Could not run GitHub CLI: {e}"))?;
    let write_result = if let Some(data) = data {
        process
            .stdin
            .take()
            .ok_or("Failed to open GitHub CLI input.")?
            .write_all(data.to_string().as_bytes())
    } else {
        Ok(())
    };
    let out = process.wait_with_output().map_err(|e| e.to_string())?;
    if write_result.is_err() || !out.status.success() {
        return Err(format!(
            "GitHub {method} {endpoint} failed; verify permissions and destination."
        ));
    }
    Ok(out.stdout)
}

fn api_json(method: &str, endpoint: &str, data: Option<&Value>) -> Result<Value, String> {
    serde_json::from_slice(&api(method, endpoint, data, false)?)
        .map_err(|_| format!("Invalid GitHub JSON for {endpoint}."))
}

fn branch_sha(req: &Request, branch: &str) -> Result<String, String> {
    let branch = api_json(
        "GET",
        &format!("repos/{}/branches/{}", req.repo, enc(branch)),
        None,
    )?;
    let sha = text(&branch["commit"], "sha")?;
    if !valid_sha(sha) {
        return Err("GitHub returned an invalid branch SHA.".into());
    }
    Ok(sha.into())
}

struct Policy {
    reference: String,
    environment: BTreeMap<String, String>,
}

fn setting(with: &Yaml, key: &str, default: &str) -> Result<String, String> {
    let candidate = match &with[key] {
        Yaml::Null => default.to_owned(),
        Yaml::String(s) => s.clone(),
        Yaml::Bool(b) => b.to_string(),
        Yaml::Number(n) => n.to_string(),
        _ => return Err(format!("Unsupported policy input {key}.")),
    };
    if candidate.contains("${{") || candidate.chars().any(char::is_control) {
        return Err(format!("Unsupported dynamic policy input {key}."));
    }
    Ok(candidate)
}

const CHECK_INPUTS: &[(&str, &str)] = &[
    ("approved-label", "INPUT_APPROVED_LABEL"),
    ("type-labels", "INPUT_TYPE_LABELS"),
    ("title-types", "INPUT_TITLE_TYPES"),
    ("title-min", "INPUT_TITLE_MIN"),
    ("title-max", "INPUT_TITLE_MAX"),
    ("template-dir", "INPUT_TEMPLATE_DIR"),
    ("default-template", "INPUT_DEFAULT_TEMPLATE"),
    ("skip-actors", "INPUT_SKIP_ACTORS"),
    ("linked-issue-sources", "INPUT_LINKED_ISSUE_SOURCES"),
    ("enable-linked-issue", "ENABLE_LINKED_ISSUE"),
    ("enable-type-label", "ENABLE_TYPE_LABEL"),
    ("enable-title-length", "ENABLE_TITLE_LENGTH"),
    ("enable-title-conventional", "ENABLE_TITLE_CONVENTIONAL"),
    ("enable-body-structure", "ENABLE_BODY_STRUCTURE"),
];

fn parse_policy(bytes: &[u8]) -> Result<Policy, String> {
    let wf: Yaml = serde_yaml_ng::from_slice(bytes)
        .map_err(|_| "Could not parse the destination policy workflow.")?;
    let mut pr = None;
    let mut branch = None;
    for job in wf["jobs"]
        .as_mapping()
        .ok_or("Missing policy jobs.")?
        .values()
    {
        if let Some(steps) = job["steps"].as_sequence() {
            for step in steps {
                let Some(usage) = step["uses"].as_str() else {
                    continue;
                };
                let (target, value) =
                    if let Some(r) = usage.strip_prefix("ailuracollective/actions/pull-request@") {
                        (&mut pr, r)
                    } else if let Some(r) =
                        usage.strip_prefix("ailuracollective/actions/branch-validation@")
                    {
                        (&mut branch, r)
                    } else {
                        continue;
                    };
                if target.replace((value, &step["with"])).is_some() || !step["if"].is_null() {
                    return Err(
                        "Multiple or conditional action steps require manual preflight.".into(),
                    );
                }
            }
        }
    }
    let (reference, with) =
        pr.ok_or("No supported Ailura PR policy action found at the destination base.")?;
    if reference.is_empty()
        || !reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
    {
        return Err("Cannot resolve the policy action revision safely.".into());
    }
    let mut environment = BTreeMap::new();
    for &(key, env) in CHECK_INPUTS {
        if !with[key].is_null() {
            environment.insert(env.into(), setting(with, key, "")?);
        }
    }
    for key in ["INPUT_APPROVED_LABEL", "INPUT_TYPE_LABELS"] {
        if environment
            .get(key)
            .is_none_or(|value: &String| value.trim().is_empty())
        {
            return Err(format!(
                "Set {key} explicitly in the trusted workflow before using delivery."
            ));
        }
    }
    if environment
        .get("INPUT_LINKED_ISSUE_SOURCES")
        .is_some_and(|s| s != "github")
        || environment
            .get("ENABLE_LINKED_ISSUE")
            .is_some_and(|s| s != "true")
    {
        return Err(
            "Only enabled GitHub issue approval is supported for this delivery workflow.".into(),
        );
    }
    if let Some((branch_ref, with)) = branch {
        if branch_ref != reference {
            return Err("Branch policy uses another Actions revision.".into());
        }
        environment.insert("ENABLE_BRANCH_NAME".into(), "true".into());
        environment.insert(
            "INPUT_BRANCH_TYPES".into(),
            setting(
                with,
                "branch-types",
                "feat,fix,chore,docs,style,refactor,perf,test,build,ci,revert",
            )?,
        );
        if environment["INPUT_BRANCH_TYPES"].is_empty() {
            return Err("Branch policy needs an explicit branch-types setting.".into());
        }
        if !setting(with, "skip-actors", "")?.is_empty() {
            return Err("Branch policy actor exemptions require manual preflight.".into());
        }
    } else {
        environment.insert("ENABLE_BRANCH_NAME".into(), "false".into());
    }
    Ok(Policy {
        reference: reference.into(),
        environment,
    })
}

fn policy(req: &Request, sha: &str) -> Result<Policy, String> {
    let endpoint = format!(
        "repos/{}/contents/.github/workflows/policy.yml?ref={sha}",
        req.repo
    );
    parse_policy(&api("GET", &endpoint, None, true)?)
}

struct PolicyFiles(PathBuf);

impl PolicyFiles {
    fn load(source: &Path, sha: &str) -> Result<Self, String> {
        let temp = Command::new("mktemp")
            .arg("-d")
            .output()
            .map_err(|e| format!("mktemp is unavailable: {e}"))?;
        if !temp.status.success() {
            return Err("Could not isolate preflight files.".into());
        }
        let name = String::from_utf8(temp.stdout).map_err(|_| "Invalid temporary path.")?;
        let dir = Self(PathBuf::from(name.trim_end_matches(['\r', '\n'])));
        if !dir.0.is_absolute() {
            return Err("Invalid temporary path.".into());
        }
        for file in [
            "pull-request/preflight.sh",
            "pull-request/linked-issue.sh",
            "pull-request/type-label.sh",
            "pull-request/pr-title-length.sh",
            "pull-request/pr-title-conventional.sh",
            "pull-request/pr-body-structure.sh",
            "lib/common.sh",
            "lib/template.sh",
            "branch-validation/branch-name.sh",
        ] {
            let contents = Command::new("git")
                .arg("-C")
                .arg(source)
                .env("GIT_NO_REPLACE_OBJECTS", "1")
                .args(["cat-file", "blob", &format!("{sha}:{file}")])
                .output()
                .map_err(|e| e.to_string())?;
            if !contents.status.success() {
                return Err(format!(
                    "Trusted Actions revision {sha} does not expose {file} in the supplied checkout. Fetch it after review and rollout."
                ));
            }
            let output = dir.0.join(file);
            let parent = output.parent().ok_or("Cannot locate policy file parent.")?;
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            fs::write(output, contents.stdout).map_err(|e| e.to_string())?;
        }
        Ok(dir)
    }
}
impl Drop for PolicyFiles {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn matches_target(pr: &Value, req: &Request) -> bool {
    pr["base"]["ref"].as_str() == Some(&req.base)
        && pr["head"]["ref"].as_str() == Some(&req.head)
        && [&pr["base"], &pr["head"]].iter().all(|side| {
            side["repo"]["full_name"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(&req.repo))
        })
}

fn draft(pr: &Value, req: &Request) -> Result<Draft, String> {
    if !matches_target(pr, req) || text(pr, "state")? != "open" {
        return Err(
            "The returned PR is not the open draft for the requested origin and branches.".into(),
        );
    }
    Ok(Draft {
        number: pr["number"].as_u64().ok_or("Missing PR number.")?,
        url: text(pr, "html_url")?.into(),
        title: text(pr, "title")?.into(),
        body: text(pr, "body")?.into(),
        draft: pr["draft"].as_bool().ok_or("Missing draft metadata.")?,
        head_sha: text(&pr["head"], "sha")?.into(),
        labels: labels(pr)?,
    })
}

impl DraftGateway for GhDraftGateway {
    fn destination(&self, req: &Request) -> Result<Destination, String> {
        if !valid_repo(&req.repo)
            || req.issue == 0
            || req.base.is_empty()
            || req.head.is_empty()
            || req.base == req.head
            || !valid_sha(&req.head_sha)
        {
            return Err(
                "Choose a valid GitHub repo, issue, distinct base and head, and a full head SHA."
                    .into(),
            );
        }
        let issue = api_json(
            "GET",
            &format!("repos/{}/issues/{}", req.repo, req.issue),
            None,
        )?;
        if !issue["pull_request"].is_null() {
            return Err("Requested issue number identifies a pull request.".into());
        }
        let issue_labels = labels(&issue)?;
        let base_sha = branch_sha(req, &req.base)?;
        let p = policy(req, &base_sha)?;
        let approval_label = p.environment["INPUT_APPROVED_LABEL"].clone();
        let allowed_labels: Vec<_> = p.environment["INPUT_TYPE_LABELS"]
            .split(',')
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map(str::to_owned)
            .collect();
        let issue_open = text(&issue, "state")? == "open";
        let mut matches = issue_labels.iter().filter(|label| {
            allowed_labels
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(label))
        });
        let issue_type_label = match (matches.next(), matches.next()) {
            (Some(label), None) => label.to_owned(),
            _ => String::new(),
        };
        let mut d = Destination {
            approval_label,
            allowed_labels,
            issue_labels,
            issue_open,
            issue_type_label,
            base_sha,
            head_sha: String::new(),
        };
        if crate::application::pr_draft::approved(&d) {
            if d.issue_type_label.is_empty() {
                return Err(
                    "The linked issue must have exactly one valid type label to propose a draft."
                        .into(),
                );
            }
            d.head_sha = branch_sha(req, &req.head)?;
        }
        Ok(d)
    }

    fn read_body(&self, req: &Request) -> Result<String, String> {
        fs::read_to_string(&req.body_file)
            .map_err(|e| format!("Could not read the proposed PR body: {e}"))
    }

    fn preflight(
        &self,
        req: &Request,
        dest: &Destination,
        body: &str,
    ) -> Result<Preflight, String> {
        let p = policy(req, &dest.base_sha)?;
        let actual = api_json(
            "GET",
            &format!(
                "repos/ailuracollective/actions/commits/{}",
                enc(&p.reference)
            ),
            None,
        )?;
        let sha = text(&actual, "sha")?;
        if !valid_sha(sha) {
            return Err("The Actions reference did not resolve to a valid commit.".into());
        }
        let files = PolicyFiles::load(&req.actions_dir, sha)?;
        let identity = api_json("GET", "user", None)?;
        let mut process = Command::new("bash");
        for &(_, env) in CHECK_INPUTS {
            process.env_remove(env);
        }
        process
            .env_remove("BASH_ENV")
            .env_remove("ENV")
            .envs(p.environment)
            .env("GH_HOST", "github.com")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_REPO", &req.repo)
            .env("BASE_SHA", &dest.base_sha)
            .env("HEAD_REF", &req.head)
            .env("AUTHOR_LOGIN", text(&identity, "login")?)
            .env("PR_TITLE", &req.title)
            .env("PR_BODY", body)
            .env(
                "PR_LABELS",
                json!([{"name":dest.issue_type_label}]).to_string(),
            );
        let result = process
            .arg(files.0.join("pull-request/preflight.sh"))
            .arg("--json")
            .output()
            .map_err(|e| format!("Could not run read-only preflight: {e}"))?;
        let parsed: Preflight = serde_json::from_slice(&result.stdout).map_err(
            |_| "Trusted preflight did not emit valid JSON; verify local tools and policy inputs.",
        )?;
        if result.status.success() != parsed.ok {
            return Err("Trusted preflight output and exit status disagree.".into());
        }
        Ok(parsed)
    }

    fn find(&self, req: &Request) -> Result<Option<Draft>, String> {
        let owner = req
            .repo
            .split('/')
            .next()
            .ok_or("Missing repository owner.")?;
        let endpoint = format!(
            "repos/{}/pulls?state=open&head={}&base={}&per_page=100",
            req.repo,
            enc(&format!("{owner}:{}", req.head)),
            enc(&req.base)
        );
        let prs = api_json("GET", &endpoint, None)?;
        let matches: Vec<_> = prs
            .as_array()
            .ok_or("Missing GitHub PR array.")?
            .iter()
            .filter(|p| matches_target(p, req))
            .collect();
        match matches.as_slice() {
            [] => Ok(None),
            [pr] => draft(pr, req).map(Some),
            _ => Err("Multiple matching PRs exist; refusing to change them.".into()),
        }
    }

    fn create(&self, req: &Request, body: &str) -> Result<Draft, String> {
        let value = api_json(
            "POST",
            &format!("repos/{}/pulls", req.repo),
            Some(&json!({
                "title": req.title, "body": body, "head": req.head, "base": req.base, "draft": true
            })),
        )?;
        draft(&value, req)
    }

    fn label(&self, req: &Request, number: u64, label: &str) -> Result<(), String> {
        api_json(
            "POST",
            &format!("repos/{}/issues/{number}/labels", req.repo),
            Some(&json!({"labels":[label]})),
        )?;
        Ok(())
    }

    fn reload(&self, req: &Request, number: u64) -> Result<Draft, String> {
        let value = api_json("GET", &format!("repos/{}/pulls/{number}", req.repo), None)?;
        draft(&value, req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_keeps_destination_vocabulary_and_rejects_dynamic_values() {
        let workflow = b"jobs:\n  pr:\n    steps:\n      - uses: ailuracollective/actions/pull-request@v2\n        with:\n          approved-label: status/ready\n          type-labels: type/task,type/bug\n";
        let parsed = parse_policy(workflow).unwrap();
        assert_eq!(parsed.reference, "v2");
        assert_eq!(parsed.environment["INPUT_APPROVED_LABEL"], "status/ready");
        assert_eq!(
            parsed.environment["INPUT_TYPE_LABELS"],
            "type/task,type/bug"
        );
        assert_eq!(parsed.environment["ENABLE_BRANCH_NAME"], "false");
        assert!(!parsed.environment.contains_key("INPUT_TITLE_MAX"));
        let dynamic =
            String::from_utf8_lossy(workflow).replace("status/ready", "${{ vars.APPROVAL }}");
        assert!(parse_policy(dynamic.as_bytes()).is_err());
    }
}
