use serde::Deserialize;

use crate::application::ports::{SourceError, SourceProvider, SourceResult};
use crate::infrastructure::cache::store::repository_parts;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

pub trait HttpRunner: Send + Sync {
    fn get_json(&self, url: &str, accept: &str, token: Option<&str>) -> SourceResult<String>;
    fn get_bytes(&self, url: &str, accept: &str, token: Option<&str>) -> SourceResult<Vec<u8>>;
}

pub struct ReqwestRunner {
    http: reqwest::Client,
    runtime: tokio::runtime::Runtime,
}

impl ReqwestRunner {
    pub fn new() -> SourceResult<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("ailura/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|err| SourceError::Remote(format!("cannot build HTTP client: {err}")))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| SourceError::Remote(format!("cannot start async runtime: {err}")))?;
        Ok(Self { http, runtime })
    }
}

impl HttpRunner for ReqwestRunner {
    fn get_json(&self, url: &str, accept: &str, token: Option<&str>) -> SourceResult<String> {
        self.runtime.block_on(async {
            let mut request = self
                .http
                .get(url)
                .header("Accept", accept)
                .header("User-Agent", concat!("ailura/", env!("CARGO_PKG_VERSION")));
            if let Some(token) = token {
                request = request.bearer_auth(token);
            }
            let response = request
                .send()
                .await
                .map_err(|err| SourceError::Remote(format!("request failed: {err}")))?;
            let status = response.status();
            let body = response
                .text()
                .await
                .map_err(|err| SourceError::Remote(format!("request failed: {err}")))?;
            if status == reqwest::StatusCode::NOT_FOUND {
                return Err(SourceError::NotFound {
                    path: url.to_string(),
                });
            }
            if !status.is_success() {
                return Err(SourceError::Remote(format!("request failed: {status}")));
            }
            Ok(body)
        })
    }

    fn get_bytes(&self, url: &str, accept: &str, token: Option<&str>) -> SourceResult<Vec<u8>> {
        self.runtime.block_on(async {
            let mut request = self
                .http
                .get(url)
                .header("Accept", accept)
                .header("User-Agent", concat!("ailura/", env!("CARGO_PKG_VERSION")));
            if let Some(token) = token {
                request = request.bearer_auth(token);
            }
            let response = request
                .send()
                .await
                .map_err(|err| SourceError::Remote(format!("request failed: {err}")))?;
            let status = response.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Err(SourceError::NotFound {
                    path: url.to_string(),
                });
            }
            let response = response
                .error_for_status()
                .map_err(|err| SourceError::Remote(format!("request failed: {err}")))?;
            Ok(response
                .bytes()
                .await
                .map_err(|err| SourceError::Remote(format!("request failed: {err}")))?
                .to_vec())
        })
    }
}

pub struct GitHubSource<R: HttpRunner> {
    repo: String,
    owner: String,
    name: String,
    token: Option<String>,
    runner: R,
}

impl GitHubSource<ReqwestRunner> {
    pub fn new(repo: &str) -> SourceResult<Self> {
        let runner = ReqwestRunner::new()?;
        Self::with_runner(repo, runner)
    }
}

impl<R: HttpRunner> GitHubSource<R> {
    pub fn with_runner(repo: &str, runner: R) -> SourceResult<Self> {
        let (owner, name) =
            repository_parts(repo).map_err(|_| SourceError::Repo { value: repo.into() })?;
        let token = std::env::var("GITHUB_TOKEN")
            .ok()
            .filter(|token| !token.trim().is_empty());
        Ok(Self {
            repo: repo.to_string(),
            owner: owner.into(),
            name: name.into(),
            token,
            runner,
        })
    }

    fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }
}

impl<R: HttpRunner> SourceProvider for GitHubSource<R> {
    fn latest_release(&self) -> SourceResult<String> {
        let url = format!(
            "https://api.github.com/repos/{}/{}/releases/latest",
            self.owner, self.name
        );
        let body = match self
            .runner
            .get_json(&url, "application/vnd.github+json", self.token())
        {
            Err(SourceError::NotFound { .. }) => {
                return Err(SourceError::NoRelease {
                    repo: self.repo.clone(),
                });
            }
            other => other?,
        };
        let release: Release = serde_json::from_str(&body)
            .map_err(|err| SourceError::Remote(format!("latest release parse failed: {err}")))?;
        Ok(release.tag_name)
    }

    fn versions(&self) -> SourceResult<Vec<String>> {
        let url = format!(
            "https://api.github.com/repos/{}/{}/releases?per_page=100",
            self.owner, self.name
        );
        let body = match self
            .runner
            .get_json(&url, "application/vnd.github+json", self.token())
        {
            Err(SourceError::NotFound { .. }) => {
                return Err(SourceError::NoRelease {
                    repo: self.repo.clone(),
                });
            }
            other => other?,
        };
        let releases: Vec<Release> = serde_json::from_str(&body)
            .map_err(|err| SourceError::Remote(format!("versions parse failed: {err}")))?;
        Ok(releases.into_iter().map(|r| r.tag_name).collect())
    }

    fn resolve_commit(&self, reference: &str) -> SourceResult<String> {
        let url =
            reference_url(&self.owner, &self.name, "commits", reference).ok_or_else(|| {
                SourceError::NoSuchVersion {
                    repo: self.repo.clone(),
                    reference: reference.to_string(),
                }
            })?;
        let body = match self
            .runner
            .get_json(&url, "application/vnd.github.sha", self.token())
        {
            Err(SourceError::NotFound { .. }) => {
                return Err(SourceError::NoSuchVersion {
                    repo: self.repo.clone(),
                    reference: reference.to_string(),
                });
            }
            other => other?,
        };
        Ok(body.trim().to_owned())
    }

    fn fetch(&self, reference: &str) -> SourceResult<Vec<u8>> {
        let url =
            reference_url(&self.owner, &self.name, "tarball", reference).ok_or_else(|| {
                SourceError::NoSuchVersion {
                    repo: self.repo.clone(),
                    reference: reference.to_string(),
                }
            })?;
        match self
            .runner
            .get_bytes(&url, "application/vnd.github+json", self.token())
        {
            Err(SourceError::NotFound { .. }) => Err(SourceError::NoSuchVersion {
                repo: self.repo.clone(),
                reference: reference.to_string(),
            }),
            other => other,
        }
    }
}

fn reference_url(owner: &str, name: &str, endpoint: &str, reference: &str) -> Option<String> {
    if matches!(reference, "" | "." | "..") {
        return None;
    }
    let mut url = reqwest::Url::parse("https://api.github.com").ok()?;
    url.path_segments_mut()
        .ok()?
        .extend(["repos", owner, name, endpoint, reference]);
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct FakeRunner {
        json: HashMap<String, String>,
        bytes: HashMap<String, Vec<u8>>,
    }
    impl HttpRunner for FakeRunner {
        fn get_json(&self, url: &str, _accept: &str, token: Option<&str>) -> SourceResult<String> {
            assert_eq!(token, Some("tok"));
            self.json.get(url).cloned().ok_or(SourceError::NotFound {
                path: url.to_string(),
            })
        }
        fn get_bytes(
            &self,
            url: &str,
            _accept: &str,
            token: Option<&str>,
        ) -> SourceResult<Vec<u8>> {
            assert_eq!(token, Some("tok"));
            self.bytes.get(url).cloned().ok_or(SourceError::NotFound {
                path: url.to_string(),
            })
        }
    }

    #[test]
    fn resolves_latest_and_commit_with_injected_runner() {
        let mut json = HashMap::new();
        json.insert(
            "https://api.github.com/repos/acme/repo/releases/latest".to_string(),
            "{\"tag_name\":\"v1.2.3\"}".to_string(),
        );
        json.insert(
            "https://api.github.com/repos/acme/repo/commits/v1.2.3".to_string(),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n".to_string(),
        );
        let runner = FakeRunner {
            json,
            bytes: HashMap::new(),
        };
        let gh = GitHubSource {
            repo: "acme/repo".into(),
            owner: "acme".into(),
            name: "repo".into(),
            token: Some("tok".into()),
            runner,
        };
        assert_eq!(gh.latest_release().unwrap(), "v1.2.3");
        assert_eq!(
            gh.resolve_commit("v1.2.3").unwrap(),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
    }
}
