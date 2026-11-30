//! What the three forge clients share (RFC 0007 §6.2): one HTTP client per
//! forge, bound to its configured host (threat T8), redirects not followed,
//! 10 s per call, bounded bodies, conditional requests (`If-None-Match`),
//! the table of answers of §4.3 (quota, `404`), and errors reduced to an
//! HTTP code or a transport class, never a body nor a header (T10).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use catalog_application::components::ForgeFailure;
use reqwest::header::{ETAG, HeaderMap, HeaderValue, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::{RequestBuilder, StatusCode, Url};
use serde::Deserialize;

const TIMEOUT: Duration = Duration::from_secs(10);
/// Largest JSON answer read (a repository or a branch is a few KiB).
pub(crate) const MAX_JSON: usize = 1024 * 1024;
/// Conditional request cache, cleared when it grows past this: about three
/// entries per repository (repository, branch, statuses).
const MAX_ETAGS: usize = 8192;
/// Largest answer kept for a `304`: with [`MAX_ETAGS`], 128 MiB at the very
/// most per forge. A larger one is simply read again.
const MAX_KEPT: usize = 16 * 1024;

/// A read at a commit (`?ref=<40 hex>`): it never changes and the pass keeps
/// it per head, so it is never asked twice. No cache entry for it.
fn pinned(url: &Url) -> bool {
    url.query_pairs()
        .any(|(k, v)| k == "ref" && v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Debug, thiserror::Error)]
pub enum ForgeError {
    #[error("forge base_url: {0}")]
    Url(String),
    #[error("forge HTTP client: {0}")]
    Client(String),
    #[error("GitHub App private key: not a readable RSA key")]
    Key,
}

pub(crate) enum Body {
    Ok(Vec<u8>),
    NotFound,
    TooLarge,
}

/// A read client of one forge. Its fields never leave the crate.
pub(crate) struct ReadHttp {
    pub(crate) http: reqwest::Client,
    base: Url,
    etags: Mutex<HashMap<String, (HeaderValue, Vec<u8>)>>,
}

/// A branch name safe in a path: `[A-Za-z0-9._/-]`, no `..`, no leading
/// `/` (the forge's own answer is not trusted to build a URL either).
pub(crate) fn branch_ok(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 255
        && !b.starts_with('/')
        && !b.contains("..")
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// A `403` that is not a quota is `Forbidden` where it means a missing
/// permission (the statuses, RFC 0008 §4.3); [`ReadHttp::fetch`] reports it
/// as unreachable everywhere else (RFC 0007 §4.3).
pub(crate) fn forbidden(f: ForgeFailure) -> ForgeFailure {
    match f {
        ForgeFailure::Unreachable(m) if m == "HTTP 403" => ForgeFailure::Forbidden,
        other => other,
    }
}

/// A body of statuses, or why there is none.
pub(crate) fn statuses(body: Body) -> Result<Vec<u8>, ForgeFailure> {
    match body {
        Body::Ok(b) => Ok(b),
        Body::NotFound => Err(ForgeFailure::Unreachable("HTTP 404".into())),
        Body::TooLarge => Err(ForgeFailure::Unreachable("answer too large".into())),
    }
}

pub(crate) fn unreachable(status: StatusCode) -> ForgeFailure {
    ForgeFailure::Unreachable(format!("HTTP {}", status.as_u16()))
}

/// `429`, or `403` with an exhausted quota (RFC 0007 §4.3). GitLab says
/// `ratelimit-remaining`, GitHub and Forgejo `x-ratelimit-remaining`.
fn quota(res: &reqwest::Response) -> Option<ForgeFailure> {
    let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok());
    let exhausted = res.status() == StatusCode::FORBIDDEN
        && (header("x-ratelimit-remaining") == Some("0")
            || header("ratelimit-remaining") == Some("0")
            || header(RETRY_AFTER.as_str()).is_some());
    (res.status() == StatusCode::TOO_MANY_REQUESTS || exhausted).then(|| ForgeFailure::Quota {
        retry_after_secs: header(RETRY_AFTER.as_str()).and_then(|v| v.trim().parse().ok()),
    })
}

fn transport(e: &reqwest::Error) -> ForgeFailure {
    ForgeFailure::Down(
        if e.is_timeout() {
            "timeout"
        } else {
            "transport error"
        }
        .into(),
    )
}

impl ReadHttp {
    /// `base_url` is the configured origin (`https://`, checked at start);
    /// `ca_pem` adds the roots of an internal CA.
    pub(crate) fn new(base_url: &str, ca_pem: Option<&[u8]>) -> Result<Self, ForgeError> {
        let base = Url::parse(base_url).map_err(|e| ForgeError::Url(e.to_string()))?;
        if base.host_str().is_none() || base.cannot_be_a_base() {
            return Err(ForgeError::Url("no host".into()));
        }
        let mut builder = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none());
        if let Some(pem) = ca_pem {
            let cert = reqwest::Certificate::from_pem(pem)
                .map_err(|e| ForgeError::Client(e.to_string()))?;
            builder = builder.add_root_certificate(cert);
        }
        let http = builder
            .build()
            .map_err(|e| ForgeError::Client(e.to_string()))?;
        Ok(Self {
            http,
            base,
            etags: Mutex::new(HashMap::new()),
        })
    }

    /// `{base}{path}`, refused if it left the configured host (it cannot,
    /// by construction from a `Slug` and a checked branch: belt and braces).
    /// `path` may hold `%2F`, kept as is (GitLab's project ids).
    pub(crate) fn url(&self, path: &str) -> Result<Url, ForgeFailure> {
        let mut url = self.base.clone();
        url.set_path(&format!("{}{path}", self.base.path().trim_end_matches('/')));
        if url.host_str() != self.base.host_str() || url.port() != self.base.port() {
            return Err(ForgeFailure::Unreachable(
                "URL left the configured host".into(),
            ));
        }
        Ok(url)
    }

    /// Sends `req` and reads its body within `limit`. With `etag_key`, a
    /// conditional request: a `304` gives back the cached body.
    pub(crate) async fn fetch(
        &self,
        mut req: RequestBuilder,
        etag_key: Option<&str>,
        limit: usize,
    ) -> Result<Body, ForgeFailure> {
        let cached = etag_key.and_then(|k| self.etags.lock().ok().and_then(|m| m.get(k).cloned()));
        if let Some((etag, _)) = &cached {
            req = req.header(IF_NONE_MATCH, etag.clone());
        }
        let mut res = req.send().await.map_err(|e| transport(&e))?;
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
            .map_err(|_| ForgeFailure::Down("transport error".into()))?
        {
            if body.len().saturating_add(chunk.len()) > limit {
                return Ok(Body::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        if body.len() <= MAX_KEPT
            && let (Some(key), Some(etag), Ok(mut m)) = (etag_key, etag, self.etags.lock())
        {
            if m.len() >= MAX_ETAGS {
                m.clear();
            }
            m.insert(key.to_owned(), (etag, body.clone()));
        }
        Ok(Body::Ok(body))
    }

    /// A conditional `GET` with `headers`.
    pub(crate) async fn get(
        &self,
        url: Url,
        headers: HeaderMap,
        limit: usize,
    ) -> Result<Body, ForgeFailure> {
        let key = (!pinned(&url)).then(|| url.as_str().to_owned());
        self.fetch(self.http.get(url).headers(headers), key.as_deref(), limit)
            .await
    }

    /// A `GET` of JSON: a `404` on a repository or a branch is the forge's
    /// or the access's doing, never a withdrawal of ownership.
    pub(crate) async fn json<T: for<'de> Deserialize<'de>>(
        &self,
        url: Url,
        headers: HeaderMap,
    ) -> Result<T, ForgeFailure> {
        parse(self.get(url, headers, MAX_JSON).await?)
    }
}

pub(crate) fn parse<T: for<'de> Deserialize<'de>>(body: Body) -> Result<T, ForgeFailure> {
    match body {
        Body::Ok(b) => serde_json::from_slice(&b)
            .map_err(|_| ForgeFailure::Unreachable("unexpected answer".into())),
        Body::NotFound => Err(ForgeFailure::Unreachable("HTTP 404".into())),
        Body::TooLarge => Err(ForgeFailure::Unreachable("answer too large".into())),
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
    fn only_a_read_at_a_commit_skips_the_cache() {
        let url = |q: &str| Url::parse(&format!("https://f.example/raw/a?ref={q}")).unwrap();
        assert!(pinned(&url("0123456789abcdef0123456789abcdef01234567")));
        assert!(!pinned(&url("main")));
        assert!(!pinned(
            &Url::parse(
                "https://f.example/commits/0123456789abcdef0123456789abcdef01234567/status"
            )
            .unwrap()
        ));
    }

    /// GitLab's `owner%2Frepo` stays one path segment, on the same host.
    #[test]
    fn an_encoded_slash_is_kept_and_the_host_too() {
        let h = ReadHttp::new("https://gitlab.com/api/v4", None).unwrap();
        assert_eq!(
            h.url("/projects/batleforc%2Fweebo").unwrap().as_str(),
            "https://gitlab.com/api/v4/projects/batleforc%2Fweebo"
        );
    }
}
