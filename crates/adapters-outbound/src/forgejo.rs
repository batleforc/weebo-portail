//! The `forgejo` forge (RFC 0007 §6.2): a small read client, written from
//! Forgejo's API documentation (`/api/v1`), not the generated
//! `forgejo-client`, which exposes every write (threat T11).
//!
//! - three `GET`s: the repository, its `catalog-info.yaml` (raw) on the
//!   default branch, the head commit of that branch;
//! - the host is the configured one, the path is built from a [`Slug`] and a
//!   checked branch name (threat T8); redirects are not followed;
//! - 10 s per call, 64 KiB for the descriptor, conditional requests
//!   (`If-None-Match`, `304`);
//! - the token lives in [`ForgeToken`], which neither prints nor
//!   serializes (threat T10), and errors carry an HTTP code, never a body.
//!
//! No method issues anything but `GET`, and the inner HTTP client cannot be
//! reached from outside:
//!
//! ```compile_fail
//! fn escape(f: catalog_adapters_outbound::forgejo::ForgejoForge) -> reqwest::Client { f.http }
//! ```

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use catalog_application::components::{FileRead, Forge, ForgeFailure};
use catalog_domain::component::RepoMeta;
use catalog_domain::descriptor::MAX_BYTES;
use catalog_domain::slug::Slug;
use reqwest::header::{AUTHORIZATION, ETAG, HeaderValue, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::{StatusCode, Url};
use serde::Deserialize;

/// The descriptor's path in a repository (Backstage's default).
pub const DESCRIPTOR: &str = "catalog-info.yaml";
const TIMEOUT: Duration = Duration::from_secs(10);
/// Largest JSON answer read (a repository or a branch is a few KiB).
const MAX_JSON: usize = 1024 * 1024;
/// Conditional request cache, cleared when it grows past this.
const MAX_ETAGS: usize = 1024;

/// A forge credential. No `Debug`, `Display`, `Clone` nor `Serialize`: it
/// cannot reach a log or a status (threat T10).
///
/// ```compile_fail
/// let t = catalog_adapters_outbound::forgejo::ForgeToken::new("x".into());
/// println!("{t:?}");
/// ```
///
/// ```compile_fail
/// let t = catalog_adapters_outbound::forgejo::ForgeToken::new("x".into());
/// let s = serde_json::to_string(&t);
/// ```
pub struct ForgeToken(String);

impl ForgeToken {
    pub fn new(token: String) -> Self {
        Self(token.trim().to_owned())
    }

    fn header(&self) -> Option<HeaderValue> {
        let mut v = HeaderValue::from_str(&format!("token {}", self.0)).ok()?;
        v.set_sensitive(true);
        Some(v)
    }
}

pub struct ForgejoForge {
    http: reqwest::Client,
    base: Url,
    token: Option<ForgeToken>,
    etags: Mutex<HashMap<String, (HeaderValue, Vec<u8>)>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ForgejoError {
    #[error("forge base_url: {0}")]
    Url(String),
    #[error("forge HTTP client: {0}")]
    Client(String),
}

#[derive(Deserialize)]
struct RepoJson {
    #[serde(default)]
    private: bool,
    #[serde(default)]
    archived: bool,
    default_branch: String,
    #[serde(default)]
    html_url: Option<String>,
}

#[derive(Deserialize)]
struct BranchJson {
    commit: CommitJson,
}

#[derive(Deserialize)]
struct CommitJson {
    id: String,
}

/// A branch name safe in a path: `[A-Za-z0-9._/-]`, no `..`, no leading
/// `/` (the forge's own answer is not trusted to build a URL either).
fn branch_ok(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 255
        && !b.starts_with('/')
        && !b.contains("..")
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

fn unreachable(status: StatusCode) -> ForgeFailure {
    ForgeFailure::Unreachable(format!("HTTP {}", status.as_u16()))
}

/// `429`, or `403` with an exhausted quota (RFC 0007 §4.3).
fn quota(res: &reqwest::Response) -> Option<ForgeFailure> {
    let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok());
    let exhausted = res.status() == StatusCode::FORBIDDEN
        && (header("x-ratelimit-remaining") == Some("0") || header(RETRY_AFTER.as_str()).is_some());
    (res.status() == StatusCode::TOO_MANY_REQUESTS || exhausted).then(|| ForgeFailure::Quota {
        retry_after_secs: header(RETRY_AFTER.as_str()).and_then(|v| v.trim().parse().ok()),
    })
}

enum Body {
    Ok(Vec<u8>),
    NotFound,
    TooLarge,
}

impl ForgejoForge {
    /// `base_url` is the configured `https://` origin (checked at start);
    /// `ca_pem` adds the roots of an internal CA.
    pub fn new(
        base_url: &str,
        token: Option<ForgeToken>,
        ca_pem: Option<&[u8]>,
    ) -> Result<Self, ForgejoError> {
        let base = Url::parse(base_url).map_err(|e| ForgejoError::Url(e.to_string()))?;
        if base.host_str().is_none() || base.cannot_be_a_base() {
            return Err(ForgejoError::Url("no host".into()));
        }
        let mut builder = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none());
        if let Some(pem) = ca_pem {
            let cert = reqwest::Certificate::from_pem(pem)
                .map_err(|e| ForgejoError::Client(e.to_string()))?;
            builder = builder.add_root_certificate(cert);
        }
        let http = builder
            .build()
            .map_err(|e| ForgejoError::Client(e.to_string()))?;
        Ok(Self {
            http,
            base,
            token,
            etags: Mutex::new(HashMap::new()),
        })
    }

    /// `{base}/api/v1/repos/{owner}/{repo}{rest}`, refused if it left the
    /// configured host (it cannot, by construction: belt and braces).
    fn url(&self, slug: &Slug, rest: &str) -> Result<Url, ForgeFailure> {
        let path = format!(
            "{}/api/v1/repos/{}/{}{rest}",
            self.base.path().trim_end_matches('/'),
            slug.owner(),
            slug.repo()
        );
        let mut url = self.base.clone();
        url.set_path(&path);
        if url.host_str() != self.base.host_str() || url.port() != self.base.port() {
            return Err(ForgeFailure::Unreachable(
                "URL left the configured host".into(),
            ));
        }
        Ok(url)
    }

    async fn get(&self, url: Url, limit: usize) -> Result<Body, ForgeFailure> {
        let key = url.as_str().to_owned();
        let mut req = self.http.get(url);
        if let Some(h) = self.token.as_ref().and_then(ForgeToken::header) {
            req = req.header(AUTHORIZATION, h);
        }
        let cached = self.etags.lock().ok().and_then(|m| m.get(&key).cloned());
        if let Some((etag, _)) = &cached {
            req = req.header(IF_NONE_MATCH, etag.clone());
        }
        let mut res = req.send().await.map_err(|e| {
            ForgeFailure::Unreachable(
                if e.is_timeout() {
                    "timeout"
                } else {
                    "transport error"
                }
                .into(),
            )
        })?;
        let status = res.status();
        if status == StatusCode::NOT_MODIFIED {
            return cached
                .map(|(_, body)| Body::Ok(body))
                .ok_or_else(|| unreachable(status));
        }
        if status == StatusCode::NOT_FOUND {
            return Ok(Body::NotFound);
        }
        if let Some(q) = quota(&res) {
            return Err(q);
        }
        if !status.is_success() {
            return Err(unreachable(status));
        }
        if res
            .content_length()
            .is_some_and(|n| n > u64::try_from(limit).unwrap_or(u64::MAX))
        {
            return Ok(Body::TooLarge);
        }
        let etag = res.headers().get(ETAG).cloned();
        let mut body = Vec::new();
        while let Some(chunk) = res
            .chunk()
            .await
            .map_err(|_| ForgeFailure::Unreachable("transport error".into()))?
        {
            if body.len().saturating_add(chunk.len()) > limit {
                return Ok(Body::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        if let (Some(etag), Ok(mut m)) = (etag, self.etags.lock()) {
            if m.len() >= MAX_ETAGS {
                m.clear();
            }
            m.insert(key, (etag, body.clone()));
        }
        Ok(Body::Ok(body))
    }

    async fn json<T: for<'de> Deserialize<'de>>(&self, url: Url) -> Result<T, ForgeFailure> {
        match self.get(url, MAX_JSON).await? {
            Body::Ok(b) => serde_json::from_slice(&b)
                .map_err(|_| ForgeFailure::Unreachable("unexpected answer".into())),
            // A 404 on the repository or the branch: the forge's or the
            // access's doing, never a withdrawal of ownership.
            Body::NotFound => Err(ForgeFailure::Unreachable("HTTP 404".into())),
            Body::TooLarge => Err(ForgeFailure::Unreachable("answer too large".into())),
        }
    }
}

impl Forge for ForgejoForge {
    async fn repo(&self, slug: &Slug) -> Result<RepoMeta, ForgeFailure> {
        let r: RepoJson = self.json(self.url(slug, "")?).await?;
        if !branch_ok(&r.default_branch) {
            return Err(ForgeFailure::Unreachable("unusable default branch".into()));
        }
        Ok(RepoMeta {
            private: r.private,
            default_branch: r.default_branch,
            archived: r.archived,
            url: r.html_url,
        })
    }

    async fn descriptor(&self, slug: &Slug, branch: &str) -> Result<FileRead, ForgeFailure> {
        if !branch_ok(branch) {
            return Err(ForgeFailure::Unreachable("unusable branch".into()));
        }
        let mut url = self.url(slug, &format!("/raw/{DESCRIPTOR}"))?;
        url.query_pairs_mut().append_pair("ref", branch);
        Ok(match self.get(url, MAX_BYTES).await? {
            Body::Ok(b) => FileRead::Found(b),
            Body::NotFound => FileRead::Absent,
            Body::TooLarge => FileRead::TooLarge,
        })
    }

    async fn head(&self, slug: &Slug, branch: &str) -> Result<String, ForgeFailure> {
        if !branch_ok(branch) {
            return Err(ForgeFailure::Unreachable("unusable branch".into()));
        }
        let b: BranchJson = self
            .json(self.url(slug, &format!("/branches/{branch}"))?)
            .await?;
        Ok(b.commit.id.chars().take(64).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names_that_could_move_the_path_are_refused() {
        for ok in ["main", "release/1.0", "v1.2_x"] {
            assert!(branch_ok(ok), "{ok}");
        }
        for bad in ["", "../admin", "a/../b", "/x", "a?b", "a#b", "a%2e", "a b"] {
            assert!(!branch_ok(bad), "{bad}");
        }
    }

    #[test]
    fn urls_stay_on_the_configured_host() {
        let f = ForgejoForge::new("https://git.weebo.poc", None, None).unwrap();
        let slug = Slug::parse("batleforc-org/WeeboDevImage").unwrap();
        assert_eq!(
            f.url(&slug, "/raw/catalog-info.yaml").unwrap().as_str(),
            "https://git.weebo.poc/api/v1/repos/batleforc-org/WeeboDevImage/raw/catalog-info.yaml"
        );
    }
}
