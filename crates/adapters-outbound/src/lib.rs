//! Operator outbound adapters (phase 1): the Argo CD Applications read with
//! the operator's account, and the catalog written in the apiserver.
//! Phase 2: the projects and their rights (`components`), the `forgejo`
//! forge (`forgejo`). Phase 3: the `github` (GitHub App) and `gitlab`
//! forges, behind one [`AnyForge`], and the public copies (`components`).

pub mod alerts;
pub mod components;
pub mod eol;
pub mod forgejo;
pub mod github;
pub mod gitlab;
mod http;
pub mod objects;
pub mod routes;
pub mod self_service;
pub mod usage;

use catalog_application::components::{
    BranchHead, FileRead, Forge, ForgeFailure, TagPage, TreeAnswer,
};
use catalog_domain::build::StatusBody;
use catalog_domain::component::RepoMeta;
use catalog_domain::interfaces::RepoPath;
use catalog_domain::slug::Slug;

/// One configured forge, whatever its `kind`: the projects pass holds one
/// list of them.
pub enum AnyForge {
    Forgejo(forgejo::ForgejoForge),
    Github(github::GithubForge),
    Gitlab(gitlab::GitlabForge),
}

impl Forge for AnyForge {
    async fn repo(&self, slug: &Slug) -> Result<RepoMeta, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.repo(slug).await,
            Self::Github(f) => f.repo(slug).await,
            Self::Gitlab(f) => f.repo(slug).await,
        }
    }

    async fn descriptor(&self, slug: &Slug, branch: &str) -> Result<FileRead, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.descriptor(slug, branch).await,
            Self::Github(f) => f.descriptor(slug, branch).await,
            Self::Gitlab(f) => f.descriptor(slug, branch).await,
        }
    }

    async fn head(&self, slug: &Slug, branch: &str) -> Result<BranchHead, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.head(slug, branch).await,
            Self::Github(f) => f.head(slug, branch).await,
            Self::Gitlab(f) => f.head(slug, branch).await,
        }
    }

    async fn tech_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &catalog_domain::interfaces::RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.tech_file(slug, rev, path).await,
            Self::Github(f) => f.tech_file(slug, rev, path).await,
            Self::Gitlab(f) => f.tech_file(slug, rev, path).await,
        }
    }

    async fn tree(&self, slug: &Slug, rev: &str) -> Result<TreeAnswer, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.tree(slug, rev).await,
            Self::Github(f) => f.tree(slug, rev).await,
            Self::Gitlab(f) => f.tree(slug, rev).await,
        }
    }

    async fn commit_statuses(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> Result<Vec<StatusBody>, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.commit_statuses(slug, rev).await,
            Self::Github(f) => f.commit_statuses(slug, rev).await,
            Self::Gitlab(f) => f.commit_statuses(slug, rev).await,
        }
    }

    async fn repo_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.repo_file(slug, rev, path).await,
            Self::Github(f) => f.repo_file(slug, rev, path).await,
            Self::Gitlab(f) => f.repo_file(slug, rev, path).await,
        }
    }

    async fn tags(&self, slug: &Slug) -> Result<TagPage, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.tags(slug).await,
            Self::Github(f) => f.tags(slug).await,
            Self::Gitlab(f) => f.tags(slug).await,
        }
    }

    async fn release(&self, slug: &Slug, tag: &str) -> Result<Option<String>, ForgeFailure> {
        match self {
            Self::Forgejo(f) => f.release(slug, tag).await,
            Self::Github(f) => f.release(slug, tag).await,
            Self::Gitlab(f) => f.release(slug, tag).await,
        }
    }
}

use std::collections::BTreeMap;

use catalog_api::{
    CatalogIndex, INDEX_NAME, LABEL_MANAGED_BY, LABEL_SOURCE, MANAGED_BY, Resource, Source,
};
use catalog_application::{ApplicationSource, CatalogStore, PortError};
use catalog_domain::{AppSource, ApplicationView, Brick, Placement, is_commit};
use k8s_openapi::api::core::v1::{ConfigMap, Namespace};
use kube::api::{
    Api, ApiResource, DeleteParams, DynamicObject, GroupVersionKind, ListParams, ObjectMeta, Patch,
    PatchParams,
};
use kube::{Client, ResourceExt};

/// Field manager of every server-side apply.
pub const FIELD_MANAGER: &str = "catalog-operator";
pub use catalog_api::LABEL_TEAM_NAMESPACE;

fn port(e: impl std::fmt::Display) -> PortError {
    PortError(e.to_string())
}

/// `applications.argoproj.io` in one namespace.
pub struct ArgoApplications {
    api: Api<DynamicObject>,
}

impl ArgoApplications {
    pub fn new(client: Client, namespace: &str) -> Self {
        let gvk = GroupVersionKind::gvk("argoproj.io", "v1alpha1", "Application");
        let ar = ApiResource::from_gvk(&gvk);
        Self {
            api: Api::namespaced_with(client, namespace, &ar),
        }
    }
}

fn status_field(app: &DynamicObject, part: &str) -> Option<String> {
    app.data
        .pointer(&format!("/status/{part}/status"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// Most `spec.sources` read: a multi-source Application has a handful.
const MAX_SOURCES: usize = 16;

/// `spec.source.repoURL` and each `spec.sources[].repoURL`.
fn repo_urls(app: &DynamicObject) -> Vec<String> {
    let one = app.data.pointer("/spec/source/repoURL");
    let many = app
        .data
        .pointer("/spec/sources")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_SOURCES)
        .filter_map(|s| s.get("repoURL"));
    one.into_iter()
        .chain(many)
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// RFC 0017 §4.2: each source with its revisions, aligned. A multi-source
/// Application pairs `spec.sources[i]` with `revisions[i]` of the last
/// `status.history[]` element and of `status.sync`; a single `spec.source`
/// with their `revision`. Only a commit is kept: an OCI digest
/// (`sha256:…`) is never one (§6.P.0). A Helm source also gives its chart
/// and the `targetRevision` of its `source(s)` in that history element:
/// the version deployed, not the one `spec` asks (phase 2).
fn sources(app: &DynamicObject) -> Vec<AppSource> {
    use serde_json::Value;
    let last = app
        .data
        .pointer("/status/history")
        .and_then(Value::as_array)
        .and_then(|h| h.last());
    let sync = app.data.pointer("/status/sync");
    let commit = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .filter(|r| is_commit(r))
            .map(str::to_owned)
    };
    // 256 characters at most: a longer one stays refused by `branch_ok`
    // and `tag_ok`.
    let revision = |s: Option<&Value>| -> String {
        s.and_then(|s| s.get("targetRevision"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(256)
            .collect()
    };
    let source = |s: &Value, at: &str, deployed: Option<&Value>| {
        let repo_url = s
            .get("repoURL")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let chart = s
            .get("chart")
            .and_then(Value::as_str)
            .or_else(|| {
                repo_url
                    .strip_prefix("oci://")
                    .and_then(|r| r.rsplit('/').next())
            })
            .filter(|c| !c.is_empty() && c.len() <= 256)
            .map(str::to_owned);
        AppSource {
            target_revision: revision(Some(s)),
            deployed: commit(last.and_then(|h| h.pointer(at))),
            synced: commit(sync.and_then(|y| y.pointer(at))),
            chart_version: chart
                .as_ref()
                .map(|_| revision(deployed))
                .filter(|v| !v.is_empty()),
            chart,
            repo_url,
        }
    };
    match app
        .data
        .pointer("/spec/sources")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    {
        Some(many) => many
            .iter()
            .take(MAX_SOURCES)
            .enumerate()
            .map(|(i, s)| {
                let deployed = last.and_then(|h| h.pointer(&format!("/sources/{i}")));
                source(s, &format!("/revisions/{i}"), deployed)
            })
            .collect(),
        None => app
            .data
            .pointer("/spec/source")
            .map(|s| vec![source(s, "/revision", last.and_then(|h| h.get("source")))])
            .unwrap_or_default(),
    }
}

/// `deployedAt` of the last `status.history[]` element, when it reads as a
/// time (RFC 0017 §4.3: unreadable, absent).
fn deployed_at(app: &DynamicObject) -> Option<String> {
    app.data
        .pointer("/status/history")
        .and_then(serde_json::Value::as_array)
        .and_then(|h| h.last())
        .and_then(|h| h.get("deployedAt"))
        .and_then(serde_json::Value::as_str)
        .filter(|t| t.len() <= 64 && t.parse::<jiff::Timestamp>().is_ok())
        .map(str::to_owned)
}

/// `status.summary.images` (RFC 0017 §4.2): 16 read, 256 characters each.
fn images(app: &DynamicObject) -> Vec<String> {
    app.data
        .pointer("/status/summary/images")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .take(16)
        .filter_map(serde_json::Value::as_str)
        .filter(|i| i.len() <= 256)
        .map(str::to_owned)
        .collect()
}

/// What the domain reads of an Application, bounded. Never
/// `status.reconciledAt` nor `status.operationState`: they move every
/// reconciliation and would rewrite every object (RFC 0017 §4.2).
fn application_view(app: &DynamicObject) -> ApplicationView {
    ApplicationView {
        // RFC 0019 §6.1: where its brick runs, to attach its alerts.
        destination_namespace: app
            .data
            .pointer("/spec/destination/namespace")
            .and_then(serde_json::Value::as_str)
            .filter(|ns| !ns.is_empty() && ns.len() <= 63)
            .map(str::to_owned),
        name: app.name_any(),
        namespace: app.namespace().unwrap_or_default(),
        repo_urls: repo_urls(app),
        project: app
            .data
            .pointer("/spec/project")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        labels: app.labels().clone(),
        annotations: app.annotations().clone(),
        sync: status_field(app, "sync"),
        health: status_field(app, "health"),
        sources: sources(app),
        deployed_at: deployed_at(app),
        images: images(app),
    }
}

impl ApplicationSource for ArgoApplications {
    async fn list(&self) -> Result<Vec<ApplicationView>, PortError> {
        Ok(components::list_all(&self.api, ListParams::default())
            .await?
            .iter()
            .map(application_view)
            .collect())
    }
}

#[cfg(test)]
mod argo_tests;

/// The catalog namespaces and the index.
pub struct KubeCatalog {
    client: Client,
    public_namespace: String,
    unclaimed_namespace: String,
}

impl KubeCatalog {
    pub fn new(client: Client, public_namespace: String, unclaimed_namespace: String) -> Self {
        Self {
            client,
            public_namespace,
            unclaimed_namespace,
        }
    }

    fn namespace(&self, placement: Placement) -> &str {
        match placement {
            Placement::Public => &self.public_namespace,
            Placement::Unclaimed => &self.unclaimed_namespace,
        }
    }

    fn resources(&self, placement: Placement) -> Api<Resource> {
        Api::namespaced(self.client.clone(), self.namespace(placement))
    }
}

fn labels(source: Source) -> BTreeMap<String, String> {
    BTreeMap::from([
        (LABEL_MANAGED_BY.to_owned(), MANAGED_BY.to_owned()),
        (LABEL_SOURCE.to_owned(), source.as_str().to_owned()),
    ])
}

impl CatalogStore for KubeCatalog {
    async fn apply(&self, brick: &Brick) -> Result<(), PortError> {
        let object = Resource {
            metadata: ObjectMeta {
                name: Some(brick.name.clone()),
                labels: Some(labels(brick.spec.source)),
                ..ObjectMeta::default()
            },
            spec: brick.spec.clone(),
            status: None,
        };
        self.resources(brick.placement)
            .patch(
                &brick.name,
                &PatchParams::apply(FIELD_MANAGER).force(),
                &Patch::Apply(&object),
            )
            .await
            .map(drop)
            .map_err(port)
    }

    async fn existing(
        &self,
        source: Source,
    ) -> Result<Vec<(Placement, String, catalog_api::ResourceSpec)>, PortError> {
        let selector = format!(
            "{LABEL_MANAGED_BY}={MANAGED_BY},{LABEL_SOURCE}={}",
            source.as_str()
        );
        let mut found = Vec::new();
        for placement in [Placement::Public, Placement::Unclaimed] {
            let params = ListParams::default().labels(&selector);
            let list = components::list_all(&self.resources(placement), params).await?;
            found.extend(list.into_iter().map(|r| (placement, r.name_any(), r.spec)));
        }
        Ok(found)
    }

    async fn delete(&self, placement: Placement, name: &str) -> Result<(), PortError> {
        match self
            .resources(placement)
            .delete(name, &DeleteParams::default())
            .await
        {
            Ok(_) => Ok(()),
            Err(kube::Error::Api(s)) if s.code == 404 => Ok(()),
            Err(e) => Err(port(e)),
        }
    }

    async fn team_namespaces(&self) -> Result<Vec<String>, PortError> {
        let api: Api<Namespace> = Api::all(self.client.clone());
        let list = api
            .list(&ListParams::default().labels(LABEL_TEAM_NAMESPACE))
            .await
            .map_err(port)?;
        Ok(list.items.iter().map(ResourceExt::name_any).collect())
    }

    async fn read_index(&self) -> Result<Option<CatalogIndex>, PortError> {
        let api: Api<ConfigMap> = Api::namespaced(self.client.clone(), &self.public_namespace);
        let Some(cm) = api.get_opt(INDEX_NAME).await.map_err(port)? else {
            return Ok(None);
        };
        // A ConfigMap created empty by the chart is no index yet.
        match cm.data {
            Some(data) if !data.is_empty() => {
                CatalogIndex::from_data(&data).map(Some).map_err(port)
            }
            _ => Ok(None),
        }
    }

    /// Server-side apply of `data` on the ConfigMap the chart created: the
    /// operator holds `patch` on it by name, never `create`.
    async fn write_index(&self, index: &CatalogIndex) -> Result<(), PortError> {
        let api: Api<ConfigMap> = Api::namespaced(self.client.clone(), &self.public_namespace);
        let cm = ConfigMap {
            metadata: ObjectMeta {
                name: Some(INDEX_NAME.to_owned()),
                ..ObjectMeta::default()
            },
            data: Some(index.to_data().map_err(port)?),
            ..ConfigMap::default()
        };
        api.patch(
            INDEX_NAME,
            &PatchParams::apply(FIELD_MANAGER).force(),
            &Patch::Apply(&cm),
        )
        .await
        .map(drop)
        .map_err(port)
    }
}
