//! What the three forge clients share (RFC 0007 §6.2): one HTTP client per
//! forge, bound to its configured host (threat T8), redirects not followed,
//! 10 s per call, bounded bodies, conditional requests (`If-None-Match`),
//! the table of answers of §4.3 (quota, `404`), and errors reduced to an
//! HTTP code or a transport class, never a body nor a header (T10).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use catalog_application::components::{ForgeFailure, TagPage};
use catalog_domain::slug::tag_ok;
use catalog_domain::technologies::tree::TreeEntry;
use reqwest::header::{ETAG, HeaderMap, HeaderValue, IF_NONE_MATCH, LINK, RETRY_AFTER};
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

/// Largest tree answer read (RFC 0014 §6.2, §18): above GitHub's own 7 MB,
/// so its `truncated` decides there; a 20 971-entry tree weighs 5.7 MB.
pub(crate) const MAX_TREE: usize = 8 * 1024 * 1024;

/// Largest list of tags read (RFC 0017 §4.3): GitLab joins each tag's
/// message and release. Larger: read as a full page without the tag.
pub(crate) const MAX_TAGS: usize = 2 * 1024 * 1024;

/// Largest release answer read (RFC 0017 §6.2).
const MAX_RELEASE: usize = 64 * 1024;

/// `url` and `tag` as one more path segment, encoded (`%` becomes `%25`):
/// never through `set_path`, which would read `%2e%2e` as `..` (T9). Only a
/// tag `tag_ok` gets one.
pub(crate) fn with_tag(mut url: Url, tag: &str) -> Option<Url> {
    if !tag_ok(tag) {
        return None;
    }
    url.path_segments_mut().ok()?.push(tag);
    Some(url)
}

/// What a body becomes before it is kept for a `304` (the list of tags:
/// 35 KiB at GitHub, past [`MAX_KEPT`], kept reduced).
type Reduce<'a> = &'a (dyn Fn(Vec<u8>) -> Result<Vec<u8>, ForgeFailure> + Sync);

/// One tag as the three forges list it: GitHub and Forgejo say
/// `commit.sha`, GitLab `commit.id`; everything else is ignored.
#[derive(Deserialize)]
struct TagItem {
    name: String,
    #[serde(default)]
    commit: Option<TagCommit>,
}

#[derive(Deserialize)]
struct TagCommit {
    #[serde(alias = "id")]
    sha: String,
}

/// A page of tags reduced to `(full, [(tag, commit)])`: only names
/// `tag_ok` (T9), commits cut at 64; `full` when the page held `per_page`.
fn reduce_tags(raw: &[u8], per_page: usize) -> Result<Vec<u8>, ForgeFailure> {
    let items: Vec<TagItem> = serde_json::from_slice(raw)
        .map_err(|_| ForgeFailure::Unreachable("unexpected answer".into()))?;
    let full = items.len() >= per_page;
    let tags: Vec<(String, String)> = items
        .into_iter()
        .filter(|t| tag_ok(&t.name))
        .filter_map(|t| Some((t.name, t.commit?.sha.chars().take(64).collect())))
        .collect();
    serde_json::to_vec(&(full, tags))
        .map_err(|_| ForgeFailure::Unreachable("unexpected answer".into()))
}

fn sha(v: &str) -> bool {
    v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A read at a commit (`?ref=<40 hex>`, or `…/git/trees/<40 hex>`): it
/// never changes and the pass keeps it per head, so it is never asked
/// twice. No cache entry for it.
fn pinned(url: &Url) -> bool {
    url.query_pairs().any(|(k, v)| k == "ref" && sha(&v))
        || url.path_segments().is_some_and(|s| {
            let s: Vec<&str> = s.collect();
            s.windows(2)
                .any(|w| matches!(w, [t, c] if *t == "trees" && sha(c)))
        })
}

/// One entry of a tree, as GitHub, Forgejo and GitLab all say it; only
/// these three fields are kept.
#[derive(Deserialize)]
pub(crate) struct TreeItem {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    mode: String,
}

impl From<TreeItem> for TreeEntry {
    fn from(t: TreeItem) -> Self {
        Self {
            path: t.path,
            kind: t.kind,
            mode: t.mode,
        }
    }
}

/// The `page_token` of a `Link: <…>; rel="next"` header (GitLab's keyset
/// pagination), and nothing else of it: the next URL is built by us, so
/// the token never leaves the configured host (threat T9). At most 256
/// characters of `[A-Za-z0-9_=-]`.
pub(crate) fn next_token(link: &str) -> Option<String> {
    let part = link.split(',').find(|p| p.contains("rel=\"next\""))?;
    let target = part.split_once('<')?.1.split_once('>')?.0;
    let url = Url::parse(target).ok()?;
    let token = url
        .query_pairs()
        .find(|(k, _)| k == "page_token")
        .map(|(_, v)| v.into_owned())?;
    (!token.is_empty()
        && token.len() <= 256
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'=' | b'-')))
    .then_some(token)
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

/// The branch rule, shared with the pass (RFC 0017 T9: a tracked ref).
pub(crate) use catalog_domain::slug::branch_ok;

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
        req: RequestBuilder,
        etag_key: Option<&str>,
        limit: usize,
    ) -> Result<Body, ForgeFailure> {
        self.fetch_linked(req, etag_key, limit, None)
            .await
            .map(|(b, _)| b)
    }

    /// A `GET` that also gives the `Link` header (2 KiB at most), never
    /// cached: one page of a list.
    pub(crate) async fn page(
        &self,
        url: Url,
        headers: HeaderMap,
        limit: usize,
    ) -> Result<(Body, Option<String>), ForgeFailure> {
        self.fetch_linked(self.http.get(url).headers(headers), None, limit, None)
            .await
    }

    async fn fetch_linked(
        &self,
        mut req: RequestBuilder,
        etag_key: Option<&str>,
        limit: usize,
        reduce: Option<Reduce<'_>>,
    ) -> Result<(Body, Option<String>), ForgeFailure> {
        let cached = etag_key.and_then(|k| self.etags.lock().ok().and_then(|m| m.get(k).cloned()));
        if let Some((etag, _)) = &cached {
            req = req.header(IF_NONE_MATCH, etag.clone());
        }
        let mut res = req.send().await.map_err(|e| transport(&e))?;
        let status = res.status();
        if status == StatusCode::NOT_MODIFIED {
            return cached
                .map(|(_, body)| (Body::Ok(body), None))
                .ok_or_else(|| unreachable(status));
        }
        if status == StatusCode::NOT_FOUND {
            return Ok((Body::NotFound, None));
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
            return Ok((Body::TooLarge, None));
        }
        let etag = res.headers().get(ETAG).cloned();
        let link = res
            .headers()
            .get(LINK)
            .and_then(|v| v.to_str().ok())
            .filter(|v| v.len() <= 2048)
            .map(str::to_owned);
        let mut body = Vec::new();
        while let Some(chunk) = res
            .chunk()
            .await
            .map_err(|_| ForgeFailure::Down("transport error".into()))?
        {
            if body.len().saturating_add(chunk.len()) > limit {
                return Ok((Body::TooLarge, None));
            }
            body.extend_from_slice(&chunk);
        }
        if let Some(reduce) = reduce {
            body = reduce(body)?;
        }
        if body.len() <= MAX_KEPT
            && let (Some(key), Some(etag), Ok(mut m)) = (etag_key, etag, self.etags.lock())
        {
            if m.len() >= MAX_ETAGS {
                m.clear();
            }
            m.insert(key.to_owned(), (etag, body.clone()));
        }
        Ok((Body::Ok(body), link))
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

    /// The first page of tags at `url` (RFC 0017 §6.2), conditional: the
    /// reduced list is kept with its ETag, so a `304` serves it (T6). A
    /// list past 2 MiB is a full page without any tag (§4.3); a `403` that
    /// is not a quota is `Forbidden` (`TagsForbidden`).
    pub(crate) async fn tags(
        &self,
        url: Url,
        headers: HeaderMap,
        per_page: usize,
    ) -> Result<TagPage, ForgeFailure> {
        let key = url.as_str().to_owned();
        let reduce = move |raw: Vec<u8>| reduce_tags(&raw, per_page);
        let (body, _) = self
            .fetch_linked(
                self.http.get(url).headers(headers),
                Some(&key),
                MAX_TAGS,
                Some(&reduce),
            )
            .await
            .map_err(forbidden)?;
        match body {
            Body::Ok(b) => {
                let (full, tags): (bool, Vec<(String, String)>) = serde_json::from_slice(&b)
                    .map_err(|_| ForgeFailure::Unreachable("unexpected answer".into()))?;
                Ok(TagPage { tags, full })
            }
            Body::TooLarge => Ok(TagPage {
                tags: Vec::new(),
                full: true,
            }),
            Body::NotFound => Err(ForgeFailure::Unreachable("HTTP 404".into())),
        }
    }

    /// The body of a release (RFC 0017 §6.2): GitHub and Forgejo say
    /// `body`, GitLab `description`. `404` or past 64 KiB: no release; a
    /// `403` that is not a quota is `Forbidden`.
    pub(crate) async fn release(
        &self,
        url: Url,
        headers: HeaderMap,
    ) -> Result<Option<String>, ForgeFailure> {
        #[derive(Deserialize)]
        struct ReleaseJson {
            #[serde(default, alias = "description")]
            body: Option<String>,
        }
        match self
            .get(url, headers, MAX_RELEASE)
            .await
            .map_err(forbidden)?
        {
            Body::Ok(b) => {
                let r: ReleaseJson = serde_json::from_slice(&b)
                    .map_err(|_| ForgeFailure::Unreachable("unexpected answer".into()))?;
                Ok(Some(r.body.unwrap_or_default()))
            }
            Body::NotFound | Body::TooLarge => Ok(None),
        }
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

    /// T9: only the token of the next page is taken, whatever host the
    /// header names; a hostile token is refused.
    #[test]
    fn the_next_page_is_a_token_never_a_url() {
        let link = r#"<https://evil.example/x?page_token=abc_DEF=-1&per_page=100>; rel="next", <https://g/x?page_token=zzz>; rel="first""#;
        assert_eq!(next_token(link).as_deref(), Some("abc_DEF=-1"));
        assert_eq!(
            next_token(r#"<https://g/x?page_token=a%2Fb>; rel="next""#),
            None
        );
        assert_eq!(
            next_token(&format!(
                r#"<https://g/x?page_token={}>; rel="next""#,
                "a".repeat(257)
            )),
            None
        );
        assert_eq!(
            next_token(r#"<https://g/x?page_token=a>; rel="prev""#),
            None
        );
        assert_eq!(next_token("garbage"), None);
    }

    #[test]
    fn only_a_read_at_a_commit_skips_the_cache() {
        let url = |q: &str| Url::parse(&format!("https://f.example/raw/a?ref={q}")).unwrap();
        assert!(pinned(&url("0123456789abcdef0123456789abcdef01234567")));
        assert!(!pinned(&url("main")));
        assert!(pinned(
            &Url::parse(
                "https://f.example/repos/a/b/git/trees/0123456789abcdef0123456789abcdef01234567?recursive=1"
            )
            .unwrap()
        ));
        assert!(!pinned(
            &Url::parse(
                "https://f.example/commits/0123456789abcdef0123456789abcdef01234567/status"
            )
            .unwrap()
        ));
    }

    /// T9: a tag is one encoded segment after `tag_ok`; an encoded dot
    /// never climbs out of the repository, even past the rule.
    #[test]
    fn a_tag_is_one_encoded_segment() {
        let base = Url::parse("https://f.example/api/v1/repos/a/b/releases/tags").unwrap();
        assert_eq!(
            with_tag(base.clone(), "v1.0.0-rc.1").unwrap().as_str(),
            "https://f.example/api/v1/repos/a/b/releases/tags/v1.0.0-rc.1"
        );
        for bad in [
            "%2e%2e/%2e%2e/x/y/releases/tags/v1",
            "..",
            "a/b",
            "v1?x",
            "",
        ] {
            assert_eq!(with_tag(base.clone(), bad), None, "{bad}");
        }
        let mut raw = base.clone();
        raw.path_segments_mut().unwrap().push("%2e%2e");
        assert!(raw.path().ends_with("/releases/tags/%252e%252e"));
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
