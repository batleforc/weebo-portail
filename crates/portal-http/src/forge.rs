//! The portal's Forgejo client for RFC 0010 phase 2 (§4.2, §6.2): who the
//! token belongs to, then **two** writes on the team repository, under the
//! person's token: the files on a new branch (`POST /contents` with
//! `new_branch`, one commit whatever their number, RFC 0012 §5.2), then
//! the pull request. Separate from the
//! operator's read client: `adapters-outbound` stays GET only.
//!
//! The token is a [`Secret`], sent as the `Authorization` header only;
//! nothing of it or of an answer body reaches a log or an error.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use portal_auth::{MAX_ANSWER_BYTES, Secret, read_capped};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// A call failed: Forgejo silent (timeout, connection), or its status.
#[derive(Debug, PartialEq, Eq)]
pub enum ForgeError {
    Unavailable,
    Status(u16),
    Unreadable,
}

/// `GET /user`. `is_admin` is required by the portal: absent counts as an
/// admin (RFC 0010 §4.2, decision 16, threat T6).
#[derive(Deserialize, Debug)]
pub struct ForgeUser {
    pub login: String,
    pub is_admin: Option<bool>,
}

#[derive(Deserialize, Debug)]
struct PayloadUser {
    username: Option<String>,
}

#[derive(Deserialize, Debug)]
struct PayloadCommit {
    id: String,
    message: String,
    author: Option<PayloadUser>,
}

#[derive(Deserialize, Debug)]
struct Branch {
    commit: PayloadCommit,
}

#[derive(Deserialize, Debug)]
struct Contents {
    last_commit_sha: String,
    content: Option<String>,
}

/// A pull request: its number, and the URL Forgejo gives (checked against
/// `forge_url` before it is shown, T15).
#[derive(Deserialize, Debug)]
pub struct Pull {
    pub number: u64,
    pub html_url: String,
}

/// What one flow writes.
pub struct Publication<'a> {
    /// `owner/repo`, from the configuration.
    pub repo: &'a str,
    /// The protected branch (`main`).
    pub base: &'a str,
    /// `(file, yaml)`, one per object: at the root, each name from its
    /// offer's checked template. One for an offer, one per step of a path.
    pub files: &'a [(&'a str, &'a str)],
    /// `selfservice/<name>-<suffix>`.
    pub branch: &'a str,
    pub message: &'a str,
    pub title: &'a str,
    pub body: &'a str,
}

#[derive(Debug)]
pub enum Published {
    /// Opened now, or found open for the flow's branch (a resume).
    Opened(Pull),
    /// Every file is on the base branch already: « déjà déclaré ».
    Already,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PublishError {
    /// 403 or 404: the person may not write there.
    Forbidden,
    /// The branch exists and is not this flow's (T14), or a write was
    /// refused as a conflict.
    Conflict,
    /// Some of a path's files are on the base branch, not all (RFC 0012
    /// §4.2): nothing is written.
    Exists,
    Unavailable,
    Other,
}

impl From<ForgeError> for PublishError {
    fn from(e: ForgeError) -> Self {
        match e {
            ForgeError::Unavailable => Self::Unavailable,
            ForgeError::Status(403 | 404) => Self::Forbidden,
            ForgeError::Status(409 | 422) => Self::Conflict,
            ForgeError::Status(_) | ForgeError::Unreadable => Self::Other,
        }
    }
}

pub struct ForgeClient {
    http: reqwest::Client,
    /// `{forge_url}/api/v1`.
    api: String,
}

impl ForgeClient {
    /// `http` carries the §6.2 timeouts (2 s connect, 5 s per call).
    pub fn new(http: reqwest::Client, forge_url: &str) -> Self {
        Self {
            http,
            api: format!("{}/api/v1", forge_url.trim_end_matches('/')),
        }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        req: reqwest::RequestBuilder,
        token: &Secret,
    ) -> Result<Option<T>, ForgeError> {
        let res = req
            .bearer_auth(token.expose())
            .send()
            .await
            .map_err(|_| ForgeError::Unavailable)?;
        let status = res.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            // Two of a flow's reads end here: drain the short body so the
            // connection is reused; what it says does not matter.
            drop(read_capped(res, 4096).await);
            return Ok(None);
        }
        // A gateway's answer: Forgejo itself did not answer.
        if matches!(status.as_u16(), 502..=504) {
            return Err(ForgeError::Unavailable);
        }
        if !status.is_success() {
            return Err(ForgeError::Status(status.as_u16()));
        }
        let body = read_capped(res, MAX_ANSWER_BYTES)
            .await
            .ok_or(ForgeError::Unavailable)?;
        serde_json::from_slice(&body)
            .map(Some)
            .map_err(|_| ForgeError::Unreadable)
    }

    /// Whose token it is. A `404` is unreadable: `/user` always exists.
    pub async fn user(&self, token: &Secret) -> Result<ForgeUser, ForgeError> {
        self.call(self.http.get(format!("{}/user", self.api)), token)
            .await?
            .ok_or(ForgeError::Unreadable)
    }

    async fn contents(
        &self,
        token: &Secret,
        repo: &str,
        file: &str,
        at: &str,
    ) -> Result<Option<Contents>, ForgeError> {
        let mut url = reqwest::Url::parse(&format!("{}/repos/{repo}/contents/{file}", self.api))
            .map_err(|_| ForgeError::Unreadable)?;
        url.query_pairs_mut().append_pair("ref", at);
        self.call(self.http.get(url), token).await
    }

    async fn branch(
        &self,
        token: &Secret,
        repo: &str,
        branch: &str,
    ) -> Result<Option<Branch>, ForgeError> {
        let req = self
            .http
            .get(format!("{}/repos/{repo}/branches/{branch}", self.api));
        self.call(req, token).await
    }

    async fn pull_for(
        &self,
        token: &Secret,
        repo: &str,
        base: &str,
        head: &str,
    ) -> Result<Option<Pull>, ForgeError> {
        let req = self
            .http
            .get(format!("{}/repos/{repo}/pulls/{base}/{head}", self.api));
        self.call(req, token).await
    }

    /// Write one: the files and their branch, in one commit
    /// (`ChangeFilesOptions`, Forgejo v16.0.7).
    async fn create_files(&self, token: &Secret, p: &Publication<'_>) -> Result<(), ForgeError> {
        let files: Vec<_> = p
            .files
            .iter()
            .map(|(path, yaml)| {
                serde_json::json!({
                    "operation": "create", "path": path, "content": STANDARD.encode(yaml),
                })
            })
            .collect();
        let body = serde_json::json!({
            "files": files,
            "message": p.message,
            "branch": p.base,
            "new_branch": p.branch,
        });
        let req = self
            .http
            .post(format!("{}/repos/{}/contents", self.api, p.repo))
            .json(&body);
        // The answer (content and commit) is read, never built.
        match self.call::<serde::de::IgnoredAny>(req, token).await? {
            Some(_) => Ok(()),
            None => Err(ForgeError::Status(404)),
        }
    }

    /// Write two: the pull request.
    async fn open_pull(&self, token: &Secret, p: &Publication<'_>) -> Result<Pull, ForgeError> {
        let body = serde_json::json!({
            "head": p.branch, "base": p.base, "title": p.title, "body": p.body,
        });
        let req = self
            .http
            .post(format!("{}/repos/{}/pulls", self.api, p.repo))
            .json(&body);
        self.call(req, token).await?.ok_or(ForgeError::Status(404))
    }

    /// The flow's branch exists: it is ours only if its head is the commit
    /// that wrote these very files with this content, by this person, with
    /// this flow's message (RFC 0010 §4.2 « Reprise », threat T14).
    async fn is_ours(
        &self,
        token: &Secret,
        login: &str,
        p: &Publication<'_>,
        head: &PayloadCommit,
    ) -> Result<bool, ForgeError> {
        let author = head.author.as_ref().and_then(|a| a.username.as_deref());
        if author != Some(login) || head.message.trim_end() != p.message.trim_end() {
            return Ok(false);
        }
        for (path, yaml) in p.files {
            let Some(file) = self.contents(token, p.repo, path, p.branch).await? else {
                return Ok(false);
            };
            let same = file
                .content
                .map(|c| c.split_whitespace().collect::<String>())
                .and_then(|c| STANDARD.decode(c).ok())
                .is_some_and(|c| c == yaml.as_bytes());
            if !same || file.last_commit_sha != head.id {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The two writes, or the resume of a flow cut between them. No retry
    /// (RFC 0010 §7.5): an error is returned as it comes.
    pub async fn publish(
        &self,
        token: &Secret,
        login: &str,
        p: &Publication<'_>,
    ) -> Result<Published, PublishError> {
        let mut on_base = 0_usize;
        for (path, _) in p.files {
            if self.contents(token, p.repo, path, p.base).await?.is_some() {
                on_base = on_base.saturating_add(1);
            }
        }
        if on_base == p.files.len() {
            return Ok(Published::Already);
        }
        if on_base > 0 {
            return Err(PublishError::Exists);
        }
        match self.branch(token, p.repo, p.branch).await? {
            None => self.create_files(token, p).await?,
            Some(b) => {
                if !self.is_ours(token, login, p, &b.commit).await? {
                    return Err(PublishError::Conflict);
                }
                if let Some(pull) = self.pull_for(token, p.repo, p.base, p.branch).await? {
                    return Ok(Published::Opened(pull));
                }
            }
        }
        match self.open_pull(token, p).await {
            Ok(pull) => Ok(Published::Opened(pull)),
            // Opened by a request whose answer was lost: it is this flow's.
            Err(ForgeError::Status(409)) => self
                .pull_for(token, p.repo, p.base, p.branch)
                .await?
                .map(Published::Opened)
                .ok_or(PublishError::Conflict),
            Err(e) => Err(e.into()),
        }
    }
}

/// `text` in a fenced block no line of it can close: one backtick more
/// than its longest run, three at least (RFC 0010 T4).
pub fn fenced(lang: &str, text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.saturating_add(1).max(3));
    format!("{fence}{lang}\n{}\n{fence}", text.trim_end_matches('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_outlasts_any_backtick_run_in_the_text() {
        assert_eq!(fenced("yaml", "a: 1\n"), "```yaml\na: 1\n```");
        let hostile = "x: \"````\n# [lien](https://evil)\"";
        let out = fenced("yaml", hostile);
        assert!(out.starts_with("`````yaml\n"), "{out}");
        assert!(out.ends_with("\n`````"));
    }

    #[test]
    fn statuses_map_to_what_the_person_reads() {
        for (e, want) in [
            (ForgeError::Status(403), PublishError::Forbidden),
            (ForgeError::Status(404), PublishError::Forbidden),
            (ForgeError::Status(422), PublishError::Conflict),
            (ForgeError::Status(409), PublishError::Conflict),
            (ForgeError::Status(500), PublishError::Other),
            (ForgeError::Unavailable, PublishError::Unavailable),
        ] {
            assert_eq!(PublishError::from(e), want);
        }
    }
}
