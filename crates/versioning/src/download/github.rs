use serde::Deserialize;

use crate::Error;
use crate::provision::Transport;
use crate::source::repository_parts;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// Resolves which version to read and fetches its snapshot over GitHub.
pub struct GitHub {
    repo: String,
    owner: String,
    name: String,
    token: Option<String>,
    http: reqwest::Client,
    runtime: tokio::runtime::Runtime,
}

impl GitHub {
    pub fn new(repo: &str) -> Result<Self, Error> {
        let (owner, name) = repository_parts(repo)?;

        let token = std::env::var("GITHUB_TOKEN")
            .ok()
            .filter(|token| !token.trim().is_empty());

        let http = reqwest::Client::builder()
            .user_agent(concat!("ailura/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|err| Error::Remote(format!("cannot build HTTP client: {err}")))?;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| Error::Remote(format!("cannot start async runtime: {err}")))?;

        Ok(Self {
            repo: repo.to_string(),
            owner: owner.into(),
            name: name.into(),
            token,
            http,
            runtime,
        })
    }
}

impl Transport for GitHub {
    fn latest_release(&self) -> Result<String, Error> {
        self.runtime.block_on(async {
            let url = format!(
                "https://api.github.com/repos/{}/{}/releases/latest",
                self.owner, self.name
            );
            let mut request = self
                .http
                .get(&url)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", concat!("ailura/", env!("CARGO_PKG_VERSION")));
            if let Some(token) = &self.token {
                request = request.bearer_auth(token);
            }
            let response = request
                .send()
                .await
                .map_err(|err| Error::Remote(format!("latest release request failed: {err}")))?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(Error::NoRelease {
                    repo: self.repo.clone(),
                });
            }
            let response = response
                .error_for_status()
                .map_err(|err| Error::Remote(format!("latest release request failed: {err}")))?;
            let release: Release = response
                .json()
                .await
                .map_err(|err| Error::Remote(format!("latest release parse failed: {err}")))?;
            Ok(release.tag_name)
        })
    }

    fn versions(&self) -> Result<Vec<String>, Error> {
        self.runtime.block_on(async {
            let url = format!(
                "https://api.github.com/repos/{}/{}/releases?per_page=100",
                self.owner, self.name
            );
            let mut request = self
                .http
                .get(&url)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", concat!("ailura/", env!("CARGO_PKG_VERSION")));
            if let Some(token) = &self.token {
                request = request.bearer_auth(token);
            }
            let response = request
                .send()
                .await
                .map_err(|err| Error::Remote(format!("versions request failed: {err}")))?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(Error::NoRelease {
                    repo: self.repo.clone(),
                });
            }
            let response = response
                .error_for_status()
                .map_err(|err| Error::Remote(format!("versions request failed: {err}")))?;
            let releases: Vec<Release> = response
                .json()
                .await
                .map_err(|err| Error::Remote(format!("versions parse failed: {err}")))?;
            Ok(releases.into_iter().map(|r| r.tag_name).collect())
        })
    }

    fn resolve_commit(&self, reference: &str) -> Result<String, Error> {
        self.runtime.block_on(async {
            self.reference_request("commits", reference, "application/vnd.github.sha")
                .await?
                .text()
                .await
                .map(|commit| commit.trim().to_owned())
                .map_err(|err| Error::Remote(format!("commit resolution failed: {err}")))
        })
    }

    fn fetch(&self, reference: &str) -> Result<Vec<u8>, Error> {
        self.runtime.block_on(async {
            Ok(self
                .reference_request("tarball", reference, "application/vnd.github+json")
                .await?
                .bytes()
                .await
                .map_err(|err| Error::Remote(format!("download failed: {err}")))?
                .to_vec())
        })
    }
}

impl GitHub {
    async fn reference_request(
        &self,
        endpoint: &str,
        reference: &str,
        accept: &str,
    ) -> Result<reqwest::Response, Error> {
        if matches!(reference, "" | "." | "..") {
            return Err(Error::NoSuchVersion {
                repo: self.repo.clone(),
                reference: reference.to_string(),
            });
        }
        let mut url = reqwest::Url::parse("https://api.github.com").expect("static URL");
        url.path_segments_mut().expect("HTTP URL").extend([
            "repos",
            &self.owner,
            &self.name,
            endpoint,
            reference,
        ]);
        let mut request = self.http.get(url).header("Accept", accept);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .await
            .map_err(|err| Error::Remote(format!("{endpoint} request failed: {err}")))?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(Error::NoSuchVersion {
                repo: self.repo.clone(),
                reference: reference.to_string(),
            });
        }
        response
            .error_for_status()
            .map_err(|err| Error::Remote(format!("{endpoint} request failed: {err}")))
    }
}
