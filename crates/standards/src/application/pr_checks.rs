use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub head: String,
    pub base_ref: String,
    pub base: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Required {
    pub name: String,
    pub app: Option<i64>,
}

#[derive(Debug)]
pub struct Observed {
    pub name: String,
    pub app: Option<i64>,
    pub state: String,
}

pub trait CheckSource {
    fn revision(&self) -> Result<Revision, String>;
    fn required(&self, base: &str) -> Result<Vec<Required>, String>;
    fn observed(&self, sha: &str) -> Result<Vec<Observed>, String>;
}

pub trait CheckGateway: Send + Sync {
    fn source<'a>(&self, repo: &'a str, pr: u64) -> Result<Box<dyn CheckSource + 'a>, String>;
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub name: String,
    pub app_id: Option<i64>,
    pub state: String,
}

#[derive(Debug, Serialize)]
pub struct CheckReport {
    pub sha: String,
    pub ok: bool,
    pub checks: Vec<Check>,
}

pub fn verify(source: &dyn CheckSource) -> Result<CheckReport, String> {
    let revision = source.revision()?;
    let mut required = source.required(&revision.base_ref)?;
    required.sort();
    required.dedup();
    if required.is_empty() {
        return Err("No authoritative required check set was found.".into());
    }
    let observed = source.observed(&revision.head)?;
    if source.revision()? != revision {
        return Err(
            "The pull request revision changed during verification. Re-run for its new head."
                .into(),
        );
    }
    let mut required_after = source.required(&revision.base_ref)?;
    required_after.sort();
    required_after.dedup();
    if required_after != required || source.revision()? != revision {
        return Err(
            "The destination checks or pull request revision changed during verification.".into(),
        );
    }
    let checks: Vec<_> = required
        .into_iter()
        .map(|check| {
            let mut matches = observed.iter().filter(|found| {
                found.name == check.name && check.app.is_none_or(|id| found.app == Some(id))
            });
            let state = match (matches.next(), matches.next()) {
                (None, _) => "missing".into(),
                (Some(found), None) => found.state.clone(),
                (Some(_), Some(_)) => "ambiguous".into(),
            };
            Check {
                name: check.name,
                app_id: check.app,
                state,
            }
        })
        .collect();
    let ok = checks.iter().all(|check| check.state == "success");
    Ok(CheckReport {
        sha: revision.head,
        ok,
        checks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fixture {
        seen: Cell<u8>,
        moving: bool,
        permission_error: bool,
        results: Vec<(&'static str, &'static str, i64)>,
    }

    impl CheckSource for Fixture {
        fn revision(&self) -> Result<Revision, String> {
            let seen = self.seen.replace(self.seen.get() + 1);
            Ok(Revision {
                head: if seen > 0 && self.moving {
                    "new"
                } else {
                    "old"
                }
                .into(),
                base_ref: "main".into(),
                base: "base".into(),
            })
        }

        fn required(&self, _: &str) -> Result<Vec<Required>, String> {
            if self.permission_error {
                return Err("Cannot read policy".into());
            }
            Ok(["Contribution policy", "Rust CI gate"]
                .into_iter()
                .map(|name| Required {
                    name: name.into(),
                    app: Some(1),
                })
                .collect())
        }

        fn observed(&self, sha: &str) -> Result<Vec<Observed>, String> {
            assert_eq!(sha, "old");
            Ok(self
                .results
                .iter()
                .map(|(name, state, app)| Observed {
                    name: (*name).into(),
                    state: (*state).into(),
                    app: Some(*app),
                })
                .collect())
        }
    }

    #[test]
    fn requires_positive_current_results_from_expected_app() {
        for (state, app, expected) in [
            ("success", 1, "success"),
            ("success", 2, "missing"),
            ("failure", 1, "failure"),
            ("pending", 1, "pending"),
            ("skipped", 1, "skipped"),
        ] {
            let mut f = Fixture {
                seen: Cell::new(0),
                moving: false,
                permission_error: false,
                results: vec![
                    ("Contribution policy", state, app),
                    ("Rust CI gate", "success", 1),
                ],
            };
            let r = verify(&f).unwrap();
            assert_eq!(r.checks[0].state, expected);
            assert_eq!(r.ok, expected == "success");
            f.results[1].1 = "failure";
            assert!(!verify(&f).unwrap().ok);
        }
    }

    #[test]
    fn head_movement_and_access_errors_are_not_green() {
        let mut f = Fixture {
            seen: Cell::new(0),
            moving: true,
            permission_error: false,
            results: vec![],
        };
        assert!(verify(&f).unwrap_err().contains("changed"));
        f.permission_error = true;
        assert!(verify(&f).unwrap_err().contains("Cannot read policy"));
    }
}
