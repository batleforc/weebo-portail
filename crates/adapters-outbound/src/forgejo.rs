//! The `forgejo` forge (RFC 0007 §6.2): a small read client, written from
//! Forgejo's API documentation (`/api/v1`), not the generated
//! `forgejo-client`, which exposes every write (threat T11).
//!
//! - three `GET`s: the repository, its `catalog-info.yaml` (raw) on the
//!   default branch, the head commit of that branch; and (RFC 0008 phase 2)
//!   five root files of closed names at that commit; (phase 3) the
//!   combined status of that commit, and never a log (threat T10);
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
//! fn escape(f: catalog_adapters_outbound::forgejo::ForgejoForge) -> reqwest::Client { f.client.http }
//! ```

use catalog_application::components::{
    BranchHead, FileRead, Forge, ForgeFailure, TagPage, TreeAnswer, TreeRead,
};
use catalog_domain::build::{self, StatusBody};
use catalog_domain::component::RepoMeta;
use catalog_domain::descriptor::MAX_BYTES;
use catalog_domain::interfaces::{MAX_DEFINITION, RepoPath};
use catalog_domain::slug::Slug;
use catalog_domain::technologies;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use serde::Deserialize;

pub use crate::http::ForgeError;
use crate::http::{
    Body, MAX_TREE, ReadHttp, TreeItem, branch_ok, forbidden, parse, statuses, with_tag,
};

/// The descriptor's path in a repository (Backstage's default).
pub const DESCRIPTOR: &str = "catalog-info.yaml";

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

    /// `Authorization: <scheme> <token>`, marked sensitive.
    pub(crate) fn header(&self, scheme: &str) -> Option<HeaderValue> {
        let mut v = HeaderValue::from_str(&format!("{scheme} {}", self.0)).ok()?;
        v.set_sensitive(true);
        Some(v)
    }

    /// The headers of every call: the token, if any.
    pub(crate) fn headers(token: Option<&Self>, scheme: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        if let Some(v) = token.and_then(|t| t.header(scheme)) {
            h.insert(AUTHORIZATION, v);
        }
        h
    }
}

pub struct ForgejoForge {
    client: ReadHttp,
    token: Option<ForgeToken>,
}

/// The repository as Forgejo and GitHub both describe it.
#[derive(Deserialize)]
pub(crate) struct RepoJson {
    #[serde(default)]
    pub(crate) private: bool,
    #[serde(default)]
    pub(crate) archived: bool,
    pub(crate) default_branch: String,
    #[serde(default)]
    pub(crate) html_url: Option<String>,
}

impl RepoJson {
    pub(crate) fn meta(self) -> Result<RepoMeta, ForgeFailure> {
        if !branch_ok(&self.default_branch) {
            return Err(ForgeFailure::Unreachable("unusable default branch".into()));
        }
        Ok(RepoMeta {
            private: self.private,
            default_branch: self.default_branch,
            archived: self.archived,
            url: self.html_url,
        })
    }
}

#[derive(Deserialize)]
struct BranchJson {
    commit: CommitJson,
    /// RFC 0010 §4.2: whether the branch is protected.
    #[serde(default)]
    protected: Option<bool>,
}

#[derive(Deserialize)]
struct CommitJson {
    id: String,
}

/// Pages of a tree read (RFC 0014 §6.2): 5 000 entries.
const TREE_PAGES: u32 = 5;
/// Forgejo's default and ceiling (`DefaultGitTreesPerPage`) [R13].
const PER_PAGE: usize = 1000;

#[derive(Deserialize)]
struct TreePage {
    tree: Option<Vec<TreeItem>>,
    total_count: Option<usize>,
}

pub(crate) fn file(body: Body) -> FileRead {
    match body {
        Body::Ok(b) => FileRead::Found(b),
        Body::NotFound => FileRead::Absent,
        Body::TooLarge => FileRead::TooLarge,
    }
}

impl ForgejoForge {
    /// `base_url` is the configured `https://` origin (checked at start);
    /// `ca_pem` adds the roots of an internal CA.
    pub fn new(
        base_url: &str,
        token: Option<ForgeToken>,
        ca_pem: Option<&[u8]>,
    ) -> Result<Self, ForgeError> {
        Ok(Self {
            client: ReadHttp::new(base_url, ca_pem)?,
            token,
        })
    }

    /// `{base}/api/v1/repos/{owner}/{repo}{rest}`.
    fn url(&self, slug: &Slug, rest: &str) -> Result<reqwest::Url, ForgeFailure> {
        self.client.url(&format!(
            "/api/v1/repos/{}/{}{rest}",
            slug.owner(),
            slug.repo()
        ))
    }

    fn headers(&self) -> HeaderMap {
        ForgeToken::headers(self.token.as_ref(), "token")
    }

    /// A file of the root at `rev` (a branch or a commit), raw. `path` is
    /// one of the closed names (the descriptor, a [`RootFile`]).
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
        let mut url = self.url(slug, &format!("/raw/{path}"))?;
        url.query_pairs_mut().append_pair("ref", rev);
        Ok(file(self.client.get(url, self.headers(), limit).await?))
    }
}

impl Forge for ForgejoForge {
    async fn repo(&self, slug: &Slug) -> Result<RepoMeta, ForgeFailure> {
        let r: RepoJson = self
            .client
            .json(self.url(slug, "")?, self.headers())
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

    /// `GET …/git/trees/{sha}?recursive=true&per_page=1000&page=N` [R13],
    /// 5 pages at most; done on an empty page or once `page × 1000`
    /// reaches `total_count`. Forgejo's `truncated` means « more pages »,
    /// so it is not read.
    async fn tree(&self, slug: &Slug, rev: &str) -> Result<TreeAnswer, ForgeFailure> {
        if !branch_ok(rev) || rev.contains('/') {
            return Err(ForgeFailure::Unreachable("unusable commit".into()));
        }
        let mut entries = Vec::new();
        for page in 1..=TREE_PAGES {
            let mut url = self.url(slug, &format!("/git/trees/{rev}"))?;
            url.query_pairs_mut()
                .append_pair("recursive", "true")
                .append_pair("per_page", &PER_PAGE.to_string())
                .append_pair("page", &page.to_string());
            let body = self.client.get(url, self.headers(), MAX_TREE).await?;
            if matches!(body, Body::TooLarge) {
                return Ok(TreeAnswer {
                    read: TreeRead::TooLarge,
                    pages: page,
                });
            }
            let t: TreePage = parse(body)?;
            let items = t.tree.unwrap_or_default();
            let done = items.is_empty()
                || usize::try_from(page)
                    .unwrap_or(usize::MAX)
                    .saturating_mul(PER_PAGE)
                    >= t.total_count.unwrap_or(0);
            entries.extend(items.into_iter().map(Into::into));
            if done {
                return Ok(TreeAnswer {
                    read: TreeRead::Listed(entries),
                    pages: page,
                });
            }
        }
        Ok(TreeAnswer {
            read: TreeRead::TooLarge,
            pages: TREE_PAGES,
        })
    }

    /// `GET …/commits/{rev}/status` [R10]: the latest status per context.
    async fn commit_statuses(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> Result<Vec<StatusBody>, ForgeFailure> {
        if !branch_ok(rev) {
            return Err(ForgeFailure::Unreachable("unusable commit".into()));
        }
        let url = self.url(slug, &format!("/commits/{rev}/status"))?;
        let body = self
            .client
            .get(url, self.headers(), build::MAX_BYTES)
            .await
            .map_err(forbidden)?;
        Ok(vec![StatusBody::Combined(statuses(body)?)])
    }

    /// `GET …/raw/{path}?ref={rev}`: `path` is a [`RepoPath`] (T4).
    async fn repo_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.raw(slug, rev, path.as_str(), MAX_DEFINITION).await
    }

    async fn head(&self, slug: &Slug, branch: &str) -> Result<BranchHead, ForgeFailure> {
        if !branch_ok(branch) {
            return Err(ForgeFailure::Unreachable("unusable branch".into()));
        }
        let b: BranchJson = self
            .client
            .json(
                self.url(slug, &format!("/branches/{branch}"))?,
                self.headers(),
            )
            .await?;
        Ok(BranchHead {
            commit: b.commit.id.chars().take(64).collect(),
            protected: b.protected,
        })
    }

    /// `GET …/tags?limit=50` (RFC 0017 §6.2): Forgejo's own page bound.
    async fn tags(&self, slug: &Slug) -> Result<TagPage, ForgeFailure> {
        let mut url = self.url(slug, "/tags")?;
        url.query_pairs_mut().append_pair("limit", "50");
        self.client.tags(url, self.headers(), 50).await
    }

    /// `GET …/releases/tags/{tag}`, the tag one encoded segment (T9).
    async fn release(&self, slug: &Slug, tag: &str) -> Result<Option<String>, ForgeFailure> {
        match with_tag(self.url(slug, "/releases/tags")?, tag) {
            Some(url) => self.client.release(url, self.headers()).await,
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
