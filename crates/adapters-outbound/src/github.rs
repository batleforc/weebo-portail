//! The `github` forge (RFC 0007 §4.1, §6.2, decision Q8): a GitHub App,
//! `Contents: read` and `Metadata: read`, and since RFC 0008 phase 3
//! `Commit statuses: read` and `Checks: read` (decision O2), installed on **chosen
//! repositories**, written from GitHub's REST documentation (API version
//! `2022-11-28`).
//!
//! - the App signs a JWT (RS256, 9 minutes) with its private key, finds the
//!   installation of a repository (`GET /repos/{o}/{r}/installation`), and
//!   creates an installation token (one hour, kept in memory) **restricted
//!   to `contents`, `metadata`, `statuses` and `checks`, all `read`**,
//!   whatever the App holds;
//! - then the three `GET`s of every forge: the repository, its
//!   `catalog-info.yaml` (raw), the head commit of the default branch; and
//!   the two reads of a commit's statuses: `…/status` and `…/check-runs`
//!   [R6]. Never a log of a run (threat T10).
//!
//! The token creation, `POST /app/installations/{id}/access_tokens`, is the
//! one request that is not a `GET` (threat T11): it writes nothing to a
//! repository. An App uninstalled, or not installed on a repository,
//! answers `404`: the forge's or the access's doing, never a withdrawal of
//! ownership (§4.3). The key lives in [`AppKey`], which neither prints nor
//! serializes (threat T10), and the inner client cannot be reached:
//!
//! ```compile_fail
//! fn escape(f: catalog_adapters_outbound::github::GithubForge) -> reqwest::Client { f.client.http }
//! ```
//!
//! ```compile_fail
//! fn show(k: catalog_adapters_outbound::github::AppKey) { println!("{k:?}"); }
//! ```

use std::collections::HashMap;
use std::sync::Mutex;

use base64::Engine as _;
use catalog_application::components::{
    BranchHead, FileRead, Forge, ForgeFailure, TagPage, TreeAnswer, TreeRead,
};
use catalog_domain::build::{self, StatusBody};
use catalog_domain::component::RepoMeta;
use catalog_domain::descriptor::MAX_BYTES;
use catalog_domain::interfaces::{MAX_DEFINITION, RepoPath};
use catalog_domain::slug::Slug;
use catalog_domain::technologies;
use jiff::{SignedDuration, Timestamp};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use reqwest::Url;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use serde::{Deserialize, Serialize};

use crate::forgejo::{DESCRIPTOR, RepoJson, file};
use crate::http::{
    Body, ForgeError, MAX_JSON, MAX_TREE, ReadHttp, TreeItem, branch_ok, forbidden, parse,
    statuses, unreachable, with_tag,
};

const API_VERSION: &str = "2022-11-28";
/// A token is renewed when less than this is left of its hour.
const RENEW_BEFORE: SignedDuration = SignedDuration::from_mins(5);
/// Most owners and installations remembered (`allowed_owners` is a handful).
const MAX_CACHED: usize = 64;

/// The App's private key (PEM, PKCS#1 `RSA PRIVATE KEY`, as GitHub hands
/// it; read without `jsonwebtoken`'s PEM feature, one dependency less). No
/// `Debug`, `Display`, `Clone` nor `Serialize` (threat T10); the inner key
/// is zeroed on drop by `jsonwebtoken`.
pub struct AppKey(EncodingKey);

impl AppKey {
    /// Refused if it is not a readable RSA key (RFC 0007 §4.3: never fall
    /// back to anonymous without saying so).
    pub fn from_pem(pem: &[u8]) -> Result<Self, ForgeError> {
        let text = std::str::from_utf8(pem).map_err(|_| ForgeError::Key)?;
        let b64: String = text
            .lines()
            .map(str::trim)
            // The PEM armour marker, not a key: gitleaks' private-key rule matches it.
            .skip_while(|l| *l != "-----BEGIN RSA PRIVATE KEY-----") // gitleaks:allow
            .skip(1)
            .take_while(|l| !l.starts_with("-----END"))
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| ForgeError::Key)?;
        let key = EncodingKey::from_rsa_der(&der);
        // `from_rsa_der` does not parse: one signature proves the key now.
        let probe = Claims {
            iat: 0,
            exp: 0,
            iss: String::new(),
        };
        jsonwebtoken::encode(&Header::new(Algorithm::RS256), &probe, &key)
            .map_err(|_| ForgeError::Key)?;
        Ok(Self(key))
    }
}

#[derive(Serialize)]
struct Claims {
    iat: i64,
    exp: i64,
    iss: String,
}

#[derive(Deserialize)]
struct InstallationJson {
    id: u64,
}

#[derive(Deserialize)]
struct TokenJson {
    token: String,
    expires_at: Timestamp,
}

/// `GET …/git/trees/{sha}` [R12]: only `truncated` and the entries.
#[derive(Deserialize)]
struct TreeJson {
    #[serde(default)]
    truncated: bool,
    #[serde(default)]
    tree: Vec<TreeItem>,
}

#[derive(Deserialize)]
struct BranchJson {
    commit: ShaJson,
    /// RFC 0010 §4.2: whether the branch is protected.
    #[serde(default)]
    protected: Option<bool>,
}

#[derive(Deserialize)]
struct ShaJson {
    sha: String,
}

/// An installation token as a sensitive header, and its expiry.
#[derive(Clone)]
struct Token {
    header: HeaderValue,
    expires_at: Timestamp,
}

pub struct GithubForge {
    client: ReadHttp,
    app_id: u64,
    key: AppKey,
    /// Owner → installation id.
    installations: Mutex<HashMap<String, u64>>,
    tokens: Mutex<HashMap<u64, Token>>,
    /// `[features.build]`: the token also asks for `statuses` and `checks`.
    statuses: bool,
}

fn sensitive(scheme: &str, secret: &str) -> Option<HeaderValue> {
    let mut v = HeaderValue::from_str(&format!("{scheme} {secret}")).ok()?;
    v.set_sensitive(true);
    Some(v)
}

/// The API of a GitHub `base_url`: `api.github.com` for `github.com`, else
/// `{base}/api/v3` (GitHub Enterprise Server).
pub fn api_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.eq_ignore_ascii_case("https://github.com") {
        "https://api.github.com".to_owned()
    } else {
        format!("{base}/api/v3")
    }
}

impl GithubForge {
    /// `api` is the API origin ([`api_url`] of the configured `base_url`).
    pub fn new(
        api: &str,
        app_id: u64,
        key: AppKey,
        ca_pem: Option<&[u8]>,
    ) -> Result<Self, ForgeError> {
        Ok(Self {
            client: ReadHttp::new(api, ca_pem)?,
            app_id,
            key,
            installations: Mutex::new(HashMap::new()),
            tokens: Mutex::new(HashMap::new()),
            statuses: false,
        })
    }

    /// With `[features.build]`: the installation token also asks to read
    /// the statuses and the checks. GitHub refuses a token that asks for a
    /// permission the App lacks, and an App made for the catalog alone
    /// holds `contents` and `metadata` only.
    #[must_use]
    pub fn with_statuses(mut self, on: bool) -> Self {
        self.statuses = on;
        self
    }

    fn headers(auth: HeaderValue, accept: &'static str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(AUTHORIZATION, auth);
        h.insert(ACCEPT, HeaderValue::from_static(accept));
        h.insert(
            "x-github-api-version",
            HeaderValue::from_static(API_VERSION),
        );
        h.insert(USER_AGENT, HeaderValue::from_static("catalog-operator"));
        h
    }

    /// The App's JWT, 9 minutes (GitHub allows 10), issued a minute in the
    /// past against clock drift.
    fn jwt(&self) -> Result<HeaderValue, ForgeFailure> {
        let now = Timestamp::now().as_second();
        let claims = Claims {
            iat: now.saturating_sub(60),
            exp: now.saturating_add(540),
            iss: self.app_id.to_string(),
        };
        let jwt = jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &self.key.0)
            .map_err(|_| ForgeFailure::Unreachable("cannot sign the App JWT".into()))?;
        sensitive("Bearer", &jwt).ok_or_else(|| ForgeFailure::Unreachable("bad JWT".into()))
    }

    fn url(&self, path: &str) -> Result<Url, ForgeFailure> {
        self.client.url(path)
    }

    async fn installation(&self, slug: &Slug) -> Result<u64, ForgeFailure> {
        if let Some(id) = self
            .installations
            .lock()
            .ok()
            .and_then(|m| m.get(slug.owner()).copied())
        {
            return Ok(id);
        }
        let url = self.url(&format!(
            "/repos/{}/{}/installation",
            slug.owner(),
            slug.repo()
        ))?;
        let i: InstallationJson = self
            .client
            .json(
                url,
                Self::headers(self.jwt()?, "application/vnd.github+json"),
            )
            .await?;
        if let Ok(mut m) = self.installations.lock() {
            if m.len() >= MAX_CACHED {
                m.clear();
            }
            m.insert(slug.owner().to_owned(), i.id);
        }
        Ok(i.id)
    }

    /// The installation token of `slug`'s owner, renewed 5 minutes before
    /// its hour runs out.
    async fn token(&self, slug: &Slug) -> Result<HeaderValue, ForgeFailure> {
        let id = self.installation(slug).await?;
        let now = Timestamp::now();
        let kept = self.tokens.lock().ok().and_then(|m| m.get(&id).cloned());
        if let Some(t) = kept.filter(|t| t.expires_at.duration_since(now) > RENEW_BEFORE) {
            return Ok(t.header);
        }
        let url = self.url(&format!("/app/installations/{id}/access_tokens"))?;
        // Restricted to what the catalog reads, whatever the App was given.
        let mut body = serde_json::json!({ "permissions": {
            "contents": "read", "metadata": "read"
        } });
        if self.statuses
            && let Some(p) = body
                .get_mut("permissions")
                .and_then(serde_json::Value::as_object_mut)
        {
            p.insert("statuses".into(), "read".into());
            p.insert("checks".into(), "read".into());
        }
        let req = self
            .client
            .http
            .post(url)
            .headers(Self::headers(self.jwt()?, "application/vnd.github+json"))
            .json(&body);
        let t: TokenJson = match self.client.fetch(req, None, MAX_JSON).await? {
            Body::NotFound => {
                // The installation is gone: forget it, ask again next time.
                if let Ok(mut m) = self.installations.lock() {
                    m.retain(|_, v| *v != id);
                }
                return Err(unreachable(reqwest::StatusCode::NOT_FOUND));
            }
            other => parse(other)?,
        };
        let header = sensitive("Bearer", &t.token)
            .ok_or_else(|| ForgeFailure::Unreachable("unexpected answer".into()))?;
        if let Ok(mut m) = self.tokens.lock() {
            if m.len() >= MAX_CACHED {
                m.clear();
            }
            m.insert(
                id,
                Token {
                    header: header.clone(),
                    expires_at: t.expires_at,
                },
            );
        }
        Ok(header)
    }

    /// A file of the root at `rev`, raw (`contents`); `path` is a closed name.
    async fn raw(
        &self,
        slug: &Slug,
        rev: &str,
        path: &str,
        limit: usize,
    ) -> Result<FileRead, ForgeFailure> {
        if !branch_ok(rev) {
            return Err(ForgeFailure::Unreachable("unusable branch".into()));
        }
        let auth = self.token(slug).await?;
        let mut url = self.url(&Self::repo_path(slug, &format!("/contents/{path}")))?;
        url.query_pairs_mut().append_pair("ref", rev);
        let body = self
            .client
            .get(
                url,
                Self::headers(auth, "application/vnd.github.raw+json"),
                limit,
            )
            .await?;
        Ok(file(body))
    }

    fn repo_path(slug: &Slug, rest: &str) -> String {
        format!("/repos/{}/{}{rest}", slug.owner(), slug.repo())
    }
}

impl Forge for GithubForge {
    async fn repo(&self, slug: &Slug) -> Result<RepoMeta, ForgeFailure> {
        let auth = self.token(slug).await?;
        let r: RepoJson = self
            .client
            .json(
                self.url(&Self::repo_path(slug, ""))?,
                Self::headers(auth, "application/vnd.github+json"),
            )
            .await?;
        r.meta()
    }

    async fn descriptor(&self, slug: &Slug, branch: &str) -> Result<FileRead, ForgeFailure> {
        self.raw(slug, branch, DESCRIPTOR, MAX_BYTES).await
    }

    async fn tech_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.raw(slug, rev, path.as_str(), technologies::MAX_FILE)
            .await
    }

    /// `GET …/git/trees/{sha}?recursive=1` [R12]: one call, 8 MiB at most;
    /// `truncated: true` or a larger body is too large.
    async fn tree(&self, slug: &Slug, rev: &str) -> Result<TreeAnswer, ForgeFailure> {
        if !branch_ok(rev) || rev.contains('/') {
            return Err(ForgeFailure::Unreachable("unusable commit".into()));
        }
        let auth = self.token(slug).await?;
        let mut url = self.url(&Self::repo_path(slug, &format!("/git/trees/{rev}")))?;
        url.query_pairs_mut().append_pair("recursive", "1");
        let body = self
            .client
            .get(
                url,
                Self::headers(auth, "application/vnd.github+json"),
                MAX_TREE,
            )
            .await?;
        let read = match body {
            Body::TooLarge => TreeRead::TooLarge,
            other => {
                let t: TreeJson = parse(other)?;
                if t.truncated {
                    TreeRead::TooLarge
                } else {
                    TreeRead::Listed(t.tree.into_iter().map(Into::into).collect())
                }
            }
        };
        Ok(TreeAnswer { read, pages: 1 })
    }

    /// `GET …/contents/{path}?ref={rev}`, raw: `path` is a [`RepoPath`] (T4).
    async fn repo_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.raw(slug, rev, path.as_str(), MAX_DEFINITION).await
    }

    /// The combined status and the check runs of `rev` [R6]. A `403` on
    /// either is a permission the App lacks (`ForgePermissionMissing`).
    async fn commit_statuses(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> Result<Vec<StatusBody>, ForgeFailure> {
        if !branch_ok(rev) {
            return Err(ForgeFailure::Unreachable("unusable commit".into()));
        }
        let auth = self.token(slug).await?;
        let mut out = Vec::new();
        for (rest, combined) in [("status", true), ("check-runs", false)] {
            let url = self.url(&Self::repo_path(slug, &format!("/commits/{rev}/{rest}")))?;
            let body = self
                .client
                .get(
                    url,
                    Self::headers(auth.clone(), "application/vnd.github+json"),
                    build::MAX_BYTES,
                )
                .await
                .map_err(forbidden)?;
            let bytes = statuses(body)?;
            out.push(if combined {
                StatusBody::Combined(bytes)
            } else {
                StatusBody::CheckRuns(bytes)
            });
        }
        Ok(out)
    }

    async fn head(&self, slug: &Slug, branch: &str) -> Result<BranchHead, ForgeFailure> {
        if !branch_ok(branch) {
            return Err(ForgeFailure::Unreachable("unusable branch".into()));
        }
        let auth = self.token(slug).await?;
        let b: BranchJson = self
            .client
            .json(
                self.url(&Self::repo_path(slug, &format!("/branches/{branch}")))?,
                Self::headers(auth, "application/vnd.github+json"),
            )
            .await?;
        Ok(BranchHead {
            commit: b.commit.sha.chars().take(64).collect(),
            protected: b.protected,
        })
    }

    /// `GET …/tags?per_page=100` (RFC 0017 §6.2), newest first.
    async fn tags(&self, slug: &Slug) -> Result<TagPage, ForgeFailure> {
        let auth = self.token(slug).await?;
        let mut url = self.url(&Self::repo_path(slug, "/tags"))?;
        url.query_pairs_mut().append_pair("per_page", "100");
        self.client
            .tags(url, Self::headers(auth, "application/vnd.github+json"), 100)
            .await
    }

    /// `GET …/releases/tags/{tag}`, the tag one encoded segment (T9).
    async fn release(&self, slug: &Slug, tag: &str) -> Result<Option<String>, ForgeFailure> {
        let Some(url) = with_tag(self.url(&Self::repo_path(slug, "/releases/tags"))?, tag) else {
            return Ok(None);
        };
        let auth = self.token(slug).await?;
        self.client
            .release(url, Self::headers(auth, "application/vnd.github+json"))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_api_of_github_com_and_of_an_enterprise_server() {
        assert_eq!(api_url("https://github.com"), "https://api.github.com");
        assert_eq!(api_url("https://github.com/"), "https://api.github.com");
        assert_eq!(api_url("https://ghe.example"), "https://ghe.example/api/v3");
    }

    #[test]
    fn a_key_that_is_not_rsa_is_refused() {
        assert!(AppKey::from_pem(b"not a key").is_err());
        assert!(
            AppKey::from_pem(
                b"-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----\n"
            )
            .is_err()
        );
    }
}
