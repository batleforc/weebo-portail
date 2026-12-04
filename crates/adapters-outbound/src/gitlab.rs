//! The `gitlab` forge (RFC 0007 §4.1, §6.2, decision Q11: gitlab.com, a
//! public test repository), written from GitLab's REST documentation
//! (`/api/v4`). A read token (`read_api`, `read_repository`), or none for a
//! public repository.
//!
//! Three `GET`s, like every forge: the project (`/projects/{owner%2Frepo}`),
//! its `catalog-info.yaml` (`/repository/files/{path}/raw?ref=`), the head
//! commit of the default branch (`/repository/branches/{branch}`). The
//! project id is the slug with its `/` encoded: one path segment, on the
//! configured host (threat T8). GitLab's `internal` visibility counts as
//! `private` (closed). The inner client cannot be reached:
//!
//! ```compile_fail
//! fn escape(f: catalog_adapters_outbound::gitlab::GitlabForge) -> reqwest::Client { f.client.http }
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
use reqwest::Url;
use reqwest::header::HeaderMap;
use serde::Deserialize;

use crate::forgejo::{DESCRIPTOR, ForgeToken, file};
use crate::http::{
    Body, ForgeError, MAX_TREE, ReadHttp, TreeItem, branch_ok, forbidden, next_token, parse,
    statuses, with_tag,
};

#[derive(Deserialize)]
struct ProjectJson {
    #[serde(default)]
    visibility: Option<String>,
    #[serde(default)]
    archived: bool,
    /// `null` for an empty project.
    #[serde(default)]
    default_branch: Option<String>,
    #[serde(default)]
    web_url: Option<String>,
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

pub struct GitlabForge {
    client: ReadHttp,
    token: Option<ForgeToken>,
}

/// Pages of a tree read (RFC 0014 §6.2): 2 000 entries, folders included.
const TREE_PAGES: u32 = 20;

impl GitlabForge {
    /// `base_url` is the configured `https://` origin (gitlab.com).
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

    /// `{base}/api/v4/projects/{owner}%2F{repo}{rest}`.
    fn url(&self, slug: &Slug, rest: &str) -> Result<Url, ForgeFailure> {
        self.client.url(&format!(
            "/api/v4/projects/{}%2F{}{rest}",
            slug.owner(),
            slug.repo()
        ))
    }

    fn headers(&self) -> HeaderMap {
        ForgeToken::headers(self.token.as_ref(), "Bearer")
    }
}

impl GitlabForge {
    /// A file of the root at `rev`, raw; `path` is a closed name.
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
        let mut url = self.url(slug, &format!("/repository/files/{path}/raw"))?;
        url.query_pairs_mut().append_pair("ref", rev);
        Ok(file(self.client.get(url, self.headers(), limit).await?))
    }
}

impl Forge for GitlabForge {
    async fn repo(&self, slug: &Slug) -> Result<RepoMeta, ForgeFailure> {
        let p: ProjectJson = self
            .client
            .json(self.url(slug, "")?, self.headers())
            .await?;
        let branch = p
            .default_branch
            .filter(|b| branch_ok(b))
            .ok_or_else(|| ForgeFailure::Unreachable("unusable default branch".into()))?;
        Ok(RepoMeta {
            private: p.visibility.as_deref() != Some("public"),
            default_branch: branch,
            archived: p.archived,
            url: p.web_url,
        })
    }

    async fn descriptor(&self, slug: &Slug, branch: &str) -> Result<FileRead, ForgeFailure> {
        self.raw(slug, branch, DESCRIPTOR, MAX_BYTES).await
    }

    /// The path as one segment, its `/` encoded, as for `repo_file`.
    async fn tech_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.raw(
            slug,
            rev,
            &path.as_str().replace('/', "%2F"),
            technologies::MAX_FILE,
        )
        .await
    }

    /// `GET …/repository/tree?recursive=true&ref=…&per_page=100&pagination=keyset`
    /// [R14], 20 pages at most. The next page is rebuilt here with the
    /// `page_token` of the `Link` header alone, never by following its URL
    /// (threat T9).
    async fn tree(&self, slug: &Slug, rev: &str) -> Result<TreeAnswer, ForgeFailure> {
        if !branch_ok(rev) {
            return Err(ForgeFailure::Unreachable("unusable commit".into()));
        }
        let mut entries = Vec::new();
        let mut token: Option<String> = None;
        for page in 1..=TREE_PAGES {
            let mut url = self.url(slug, "/repository/tree")?;
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("recursive", "true")
                    .append_pair("ref", rev)
                    .append_pair("per_page", "100")
                    .append_pair("pagination", "keyset");
                if let Some(t) = &token {
                    q.append_pair("page_token", t);
                }
            }
            let (body, link) = self.client.page(url, self.headers(), MAX_TREE).await?;
            if matches!(body, Body::TooLarge) {
                return Ok(TreeAnswer {
                    read: TreeRead::TooLarge,
                    pages: page,
                });
            }
            let items: Vec<TreeItem> = parse(body)?;
            entries.extend(items.into_iter().map(Into::into));
            token = link.as_deref().and_then(next_token);
            if token.is_none() {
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

    /// `GET /projects/:id/repository/commits/:sha/statuses` [R7]. Its jobs'
    /// logs are never asked (threat T10).
    async fn commit_statuses(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> Result<Vec<StatusBody>, ForgeFailure> {
        if !branch_ok(rev) || rev.contains('/') {
            return Err(ForgeFailure::Unreachable("unusable commit".into()));
        }
        let url = self.url(slug, &format!("/repository/commits/{rev}/statuses"))?;
        let body = self
            .client
            .get(url, self.headers(), build::MAX_BYTES)
            .await
            .map_err(forbidden)?;
        Ok(vec![StatusBody::Gitlab(statuses(body)?)])
    }

    /// `GET …/repository/files/{path}/raw?ref={rev}`: GitLab wants the
    /// path as one segment, its `/` encoded; `path` is a [`RepoPath`] (T4).
    async fn repo_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.raw(
            slug,
            rev,
            &path.as_str().replace('/', "%2F"),
            MAX_DEFINITION,
        )
        .await
    }

    async fn head(&self, slug: &Slug, branch: &str) -> Result<BranchHead, ForgeFailure> {
        if !branch_ok(branch) {
            return Err(ForgeFailure::Unreachable("unusable branch".into()));
        }
        // A branch is one path segment too: `release/1.0` → `release%2F1.0`.
        let b: BranchJson = self
            .client
            .json(
                self.url(
                    slug,
                    &format!("/repository/branches/{}", branch.replace('/', "%2F")),
                )?,
                self.headers(),
            )
            .await?;
        Ok(BranchHead {
            commit: b.commit.id.chars().take(64).collect(),
            protected: b.protected,
        })
    }

    /// `GET …/repository/tags?per_page=100` (RFC 0017 §6.2), newest first;
    /// each tag carries its message and release, hence 2 MiB read.
    async fn tags(&self, slug: &Slug) -> Result<TagPage, ForgeFailure> {
        let mut url = self.url(slug, "/repository/tags")?;
        url.query_pairs_mut().append_pair("per_page", "100");
        self.client.tags(url, self.headers(), 100).await
    }

    /// `GET …/releases/{tag}`, the tag one encoded segment (T9).
    async fn release(&self, slug: &Slug, tag: &str) -> Result<Option<String>, ForgeFailure> {
        match with_tag(self.url(slug, "/releases")?, tag) {
            Some(url) => self.client.release(url, self.headers()).await,
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_one_project_segment_on_the_configured_host() {
        let f = GitlabForge::new("https://gitlab.com", None, None).unwrap();
        let slug = Slug::parse("batleforc/weebo-test").unwrap();
        assert_eq!(
            f.url(&slug, "/repository/files/catalog-info.yaml/raw")
                .unwrap()
                .as_str(),
            "https://gitlab.com/api/v4/projects/batleforc%2Fweebo-test/repository/files/catalog-info.yaml/raw"
        );
    }
}
