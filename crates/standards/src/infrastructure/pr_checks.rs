use std::{collections::BTreeSet, process::Command};

use serde_json::Value;

use crate::application::pr_checks::{CheckGateway, CheckSource, Observed, Required, Revision};

pub struct GitHubChecks<'a> {
    repo: &'a str,
    pr: u64,
}

impl<'a> GitHubChecks<'a> {
    pub fn new(repo: &'a str, pr: u64) -> Result<Self, String> {
        let parts: Vec<_> = repo.split('/').collect();
        if pr == 0
            || parts.len() != 2
            || parts.iter().any(|p| {
                p.is_empty()
                    || *p == "."
                    || *p == ".."
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            })
        {
            return Err("Expected a GitHub owner/repo and a positive pull request number.".into());
        }
        Ok(Self { repo, pr })
    }

    fn read(&self, path: &str, pages: bool) -> Result<Vec<Value>, String> {
        let endpoint = format!("repos/{}/{path}", self.repo);
        let mut cmd = Command::new("gh");
        cmd.args(["api", "--hostname", "github.com", "--method", "GET"]);
        if pages {
            cmd.arg("--paginate");
        }
        let out = cmd
            .arg(&endpoint)
            .env("GH_PROMPT_DISABLED", "1")
            .output()
            .map_err(|e| format!("Could not run GitHub CLI: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Could not verify GitHub data for {endpoint}; check repository and permissions."
            ));
        }
        let result: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
            .into_iter()
            .collect::<Result<_, _>>()
            .map_err(|_| format!("Invalid GitHub response for {endpoint}"))?;
        if result.is_empty() {
            return Err(format!("Empty GitHub response for {endpoint}"));
        }
        Ok(result)
    }

    fn object(&self, path: &str) -> Result<Value, String> {
        let mut values = self.read(path, false)?;
        if values.len() != 1 || !values[0].is_object() {
            return Err(format!("Expected a GitHub object for {path}"));
        }
        Ok(values.remove(0))
    }
}

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("GitHub did not return {key}."))
}

fn array<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], String> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("GitHub did not return a {name} array."))
}

fn sha(value: &Value) -> Result<String, String> {
    let value = field(value, "sha")?;
    if value.len() != 40 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("GitHub returned an invalid commit SHA.".into());
    }
    Ok(value.into())
}

fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn required_context(value: &Value, id: &str) -> Result<Required, String> {
    let app = if value[id].is_null() {
        None
    } else {
        Some(
            value[id]
                .as_i64()
                .ok_or("GitHub returned an invalid check integration.")?,
        )
        .filter(|id| *id > 0)
    };
    Ok(Required {
        name: field(value, "context")?.into(),
        app,
    })
}

impl CheckSource for GitHubChecks<'_> {
    fn revision(&self) -> Result<Revision, String> {
        let pr = self.object(&format!("pulls/{}", self.pr))?;
        if field(&pr, "state")? != "open" {
            return Err("The pull request is not open.".into());
        }
        Ok(Revision {
            head: sha(&pr["head"])?,
            base: sha(&pr["base"])?,
            base_ref: field(&pr["base"], "ref")?.into(),
        })
    }

    fn required(&self, base: &str) -> Result<Vec<Required>, String> {
        let base = encoded(base);
        let mut checks = Vec::new();
        for page in self.read(&format!("rules/branches/{base}?per_page=100"), true)? {
            for rule in array(&page, "branch rules")? {
                match field(rule, "type")? {
                    "required_status_checks" => {
                        for c in
                            array(&rule["parameters"]["required_status_checks"], "rule checks")?
                        {
                            checks.push(required_context(c, "integration_id")?);
                        }
                    }
                    "workflows" | "required_workflows" => {
                        return Err("Required workflows are not supported by this verifier.".into());
                    }
                    _ => {}
                }
            }
        }
        let branch = self.object(&format!("branches/{base}"))?;
        let legacy = &branch["protection"];
        match legacy["enabled"].as_bool() {
            Some(false) => {}
            Some(true) => {
                // The branch summary can omit details such as the required GitHub App.
                let policy = self.object(&format!("branches/{base}/protection"))?;
                let required = &policy["required_status_checks"];
                if !required.is_null() {
                    if let Some(entries) = required["checks"]
                        .as_array()
                        .filter(|entries| !entries.is_empty())
                    {
                        for c in entries {
                            checks.push(required_context(c, "app_id")?);
                        }
                    } else {
                        for c in array(&required["contexts"], "legacy contexts")? {
                            let name = c
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .ok_or("Invalid legacy context.")?;
                            checks.push(Required {
                                name: name.into(),
                                app: None,
                            });
                        }
                    }
                }
            }
            None if branch["protected"].as_bool() == Some(false) => {}
            _ => return Err("GitHub did not expose the branch's legacy protection state.".into()),
        }
        Ok(checks)
    }

    fn observed(&self, head: &str) -> Result<Vec<Observed>, String> {
        let mut out = Vec::new();
        for page in self.read(
            &format!("commits/{head}/check-runs?filter=latest&per_page=100"),
            true,
        )? {
            for run in array(&page["check_runs"], "check runs")? {
                if field(run, "head_sha")? != head {
                    return Err("GitHub returned a run for another SHA.".into());
                }
                let state = if field(run, "status")? == "completed" {
                    field(run, "conclusion")?
                } else {
                    "pending"
                };
                out.push(Observed {
                    name: field(run, "name")?.into(),
                    app: run["app"]["id"].as_i64(),
                    state: state.into(),
                });
            }
        }
        let mut seen = BTreeSet::new();
        // This endpoint returns commit statuses newest first, including superseded statuses.
        for page in self.read(&format!("commits/{head}/statuses?per_page=100"), true)? {
            for status in array(&page, "commit statuses")? {
                let name = field(status, "context")?;
                if seen.insert(name.to_owned()) {
                    out.push(Observed {
                        name: name.into(),
                        app: None,
                        state: field(status, "state")?.into(),
                    });
                }
            }
        }
        Ok(out)
    }
}

pub struct GhCheckGateway;

impl CheckGateway for GhCheckGateway {
    fn source<'a>(&self, repo: &'a str, pr: u64) -> Result<Box<dyn CheckSource + 'a>, String> {
        Ok(Box::new(GitHubChecks::new(repo, pr)?))
    }
}
