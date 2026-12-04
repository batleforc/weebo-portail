//! The relay to the apiserver (RFC 0007 §5.1, threat T4). The portal has no
//! Kubernetes identity: the only way to a client is
//! [`KubeClient::for_viewer`], which takes the signed-in user's token, and
//! the client exposes reads only (`get`, `list`), and the review of the
//! viewer's own rights (`SelfSubjectRulesReview`, RFC 0007 §5.4), which
//! reads nothing but what the apiserver grants the caller.
//!
//! ```
//! # async fn page(c: &portal_http::relay::KubeClient) -> Result<(), kube::Error> {
//! let bricks = c.list_resources("catalog-public", None).await?;
//! # Ok(()) }
//! ```
//!
//! The inner client cannot be reached, so no write can be issued with it:
//!
//! ```compile_fail
//! fn escape(c: portal_http::relay::KubeClient) -> kube::Client { c.0 }
//! ```

use std::path::PathBuf;
use std::time::Duration;

use axum::http::Uri;
use catalog_api::clone_log::{CLONE_CONTAINER, MAX_BYTES, RawLog, WORKSPACE_ID_LABEL};
use catalog_api::{
    CatalogBuild, CatalogOperations, Component, Resource, SelfServiceOffer, USAGE_NAME,
    WorkspaceUsage,
};
use futures::AsyncReadExt;
use k8s_openapi::api::authentication::v1::{SelfSubjectReview, UserInfo};
use k8s_openapi::api::authorization::v1::{
    SelfSubjectRulesReview, SelfSubjectRulesReviewSpec, SubjectRulesReviewStatus,
};
use k8s_openapi::api::core::v1::{ConfigMap, Event, Pod};
use kube::ResourceExt;
use kube::api::{
    Api, ApiResource, DynamicObject, GroupVersionKind, ListParams, LogParams, ObjectList,
    PostParams,
};
use portal_auth::Viewer;
use secrecy::SecretString;

use crate::dashboard::DevWorkspace;

/// One page of a list (RFC 0007 §4.4).
pub const PAGE: u32 = 100;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("building the client for the viewer: {0}")]
    Build(String),
}

/// Makes the client that acts as `viewer`. Production: [`TokenClients`],
/// the viewer's bearer token. Tests hand in their own (envtest has no OIDC).
pub trait ClientSource: Send + Sync {
    fn client_for(&self, viewer: &Viewer) -> Result<kube::Client, ClientError>;
}

/// The apiserver, reached with the viewer's token and the cluster's CA
/// (`kube-root-ca.crt`). No service account token is ever read.
pub struct TokenClients {
    pub api_url: Uri,
    pub ca_file: PathBuf,
}

impl ClientSource for TokenClients {
    // shortcut: one client (and TLS setup) per request; a shared connection
    // pool with a per-request Authorization header if the load asks for it.
    fn client_for(&self, viewer: &Viewer) -> Result<kube::Client, ClientError> {
        let mut config = kube::Config::new(self.api_url.clone());
        config.root_cert_file = Some(self.ca_file.clone());
        config.connect_timeout = Some(Duration::from_secs(5));
        config.read_timeout = Some(Duration::from_secs(10));
        config.auth_info.token = Some(SecretString::from(viewer.token().expose().to_owned()));
        kube::Client::try_from(config).map_err(|e| ClientError::Build(e.to_string()))
    }
}

/// RFC 0007 §10.1 `portal_kube_requests_total{verb,status}`: every request
/// to the apiserver, by verb (`get`, `list`, `create`) and HTTP status, or
/// `error` when none came back (§10.2: the apiserver is unreachable).
static KUBE_REQUESTS: std::sync::LazyLock<opentelemetry::metrics::Counter<u64>> =
    std::sync::LazyLock::new(|| {
        opentelemetry::global::meter("portal")
            .u64_counter("weebo_portal_kube_requests")
            .with_description("Requests to the apiserver as the viewer, by verb and status")
            .build()
    });

/// The verb of a request of this relay. shortcut: a `GET` with `limit=` is
/// a list (every list here sets one), the other `GET`s are gets; parse the
/// path if a list without limit is ever added.
fn verb(req: &axum::http::Request<kube::client::Body>) -> &'static str {
    match *req.method() {
        axum::http::Method::GET
            if req
                .uri()
                .query()
                .is_some_and(|q| q.split('&').any(|p| p.starts_with("limit="))) =>
        {
            "list"
        }
        axum::http::Method::GET => "get",
        axum::http::Method::POST => "create",
        _ => "other",
    }
}

/// `client`, each request counted in `KUBE_REQUESTS`.
fn counted(client: kube::Client) -> kube::Client {
    let namespace = client.default_namespace().to_owned();
    let service = tower::service_fn(move |req: axum::http::Request<kube::client::Body>| {
        let client = client.clone();
        let verb = verb(&req);
        async move {
            let res = client.send(req).await;
            let status = res
                .as_ref()
                .map_or_else(|_| "error".to_owned(), |r| r.status().as_u16().to_string());
            KUBE_REQUESTS.add(
                1,
                &[
                    opentelemetry::KeyValue::new("verb", verb),
                    opentelemetry::KeyValue::new("status", status),
                ],
            );
            res
        }
    });
    kube::Client::new(service, namespace)
}

/// Reads only, as the viewer.
pub struct KubeClient(kube::Client);

impl KubeClient {
    pub fn for_viewer(source: &dyn ClientSource, viewer: &Viewer) -> Result<Self, ClientError> {
        source.client_for(viewer).map(|c| Self(counted(c)))
    }

    /// One page of the bricks of `namespace`.
    pub async fn list_resources(
        &self,
        namespace: &str,
        page: Option<&str>,
    ) -> Result<ObjectList<Resource>, kube::Error> {
        let mut params = ListParams::default().limit(PAGE);
        if let Some(token) = page {
            params = params.continue_token(token);
        }
        Api::<Resource>::namespaced(self.0.clone(), namespace)
            .list(&params)
            .await
    }

    pub async fn get_config_map(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<ConfigMap, kube::Error> {
        Api::<ConfigMap>::namespaced(self.0.clone(), namespace)
            .get(name)
            .await
    }

    /// One page (100) of the projects of `namespace`.
    pub async fn list_components(
        &self,
        namespace: &str,
    ) -> Result<ObjectList<Component>, kube::Error> {
        Api::<Component>::namespaced(self.0.clone(), namespace)
            .list(&ListParams::default().limit(PAGE))
            .await
    }

    pub async fn get_component(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<Component, kube::Error> {
        Api::<Component>::namespaced(self.0.clone(), namespace)
            .get(name)
            .await
    }

    /// A Build tab (RFC 0008 §4.4): read by the apiserver's own rights.
    pub async fn get_build(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<CatalogBuild, kube::Error> {
        Api::<CatalogBuild>::namespaced(self.0.clone(), namespace)
            .get(name)
            .await
    }

    /// An Exploitation tab (RFC 0008 phase 5): read by the apiserver's own rights.
    pub async fn get_operations(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<CatalogOperations, kube::Error> {
        Api::<CatalogOperations>::namespaced(self.0.clone(), namespace)
            .get(name)
            .await
    }

    /// A plugin's tab (RFC 0020 §6.4): read by the apiserver's own rights.
    pub async fn get_panel(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<catalog_api::panel::CatalogPanel, kube::Error> {
        Api::<catalog_api::panel::CatalogPanel>::namespaced(self.0.clone(), namespace)
            .get(name)
            .await
    }

    /// One page (100) of the Exploitation tabs of `namespace` (RFC 0019
    /// §6.3: their alerts, for « Ce qui bloque »).
    pub async fn list_operations(
        &self,
        namespace: &str,
    ) -> Result<ObjectList<CatalogOperations>, kube::Error> {
        Api::<CatalogOperations>::namespaced(self.0.clone(), namespace)
            .list(&ListParams::default().limit(PAGE))
            .await
    }

    /// One page (100) of the Build tabs of `namespace`.
    pub async fn list_builds(
        &self,
        namespace: &str,
    ) -> Result<ObjectList<CatalogBuild>, kube::Error> {
        Api::<CatalogBuild>::namespaced(self.0.clone(), namespace)
            .list(&ListParams::default().limit(PAGE))
            .await
    }

    pub async fn get_resource(&self, namespace: &str, name: &str) -> Result<Resource, kube::Error> {
        Api::<Resource>::namespaced(self.0.clone(), namespace)
            .get(name)
            .await
    }

    /// One page (100) of the self-service offers (RFC 0010 §5.1), readable
    /// through `catalog-selfservice-reader`.
    pub async fn list_offers(&self) -> Result<ObjectList<SelfServiceOffer>, kube::Error> {
        Api::<SelfServiceOffer>::all(self.0.clone())
            .list(&ListParams::default().limit(PAGE))
            .await
    }

    pub async fn get_offer(&self, name: &str) -> Result<SelfServiceOffer, kube::Error> {
        Api::<SelfServiceOffer>::all(self.0.clone()).get(name).await
    }

    /// The name of the `ForgejoUser` of `namespace` whose `spec.username`
    /// is `login` (RFC 0010 §4.2, decision 11), read with the viewer's
    /// token. Case ignored, as Forgejo and its operator's policy do.
    // shortcut: one page (100) of a team's ForgejoUsers, paginate if a team outgrows it.
    pub async fn forgejo_user(
        &self,
        namespace: &str,
        login: &str,
    ) -> Result<Option<String>, kube::Error> {
        let users = ApiResource::from_gvk_with_plural(
            &GroupVersionKind::gvk("forgejo.weebo.io", "v1alpha1", "ForgejoUser"),
            "forgejousers",
        );
        let list = Api::<DynamicObject>::namespaced_with(self.0.clone(), namespace, &users)
            .list(&ListParams::default().limit(PAGE))
            .await?;
        Ok(list
            .items
            .into_iter()
            .find(|u| {
                u.data
                    .pointer("/spec/username")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|n| n.eq_ignore_ascii_case(login))
            })
            .and_then(|u| u.metadata.name))
    }

    /// Whether the viewer reads the team namespace `namespace` (RFC 0010
    /// §4.2, RFC 0007 §5.4): one `Component` listed at most, with their
    /// token; a refusal is not their team.
    pub async fn reads_team(&self, namespace: &str) -> Result<(), kube::Error> {
        Api::<Component>::namespaced(self.0.clone(), namespace)
            .list(&ListParams::default().limit(1))
            .await
            .map(drop)
    }

    /// Who the apiserver says the viewer is: the user name and the groups
    /// its own claim mappings made of the token, which is what RBAC decides
    /// on (the token's `groups` claim is only their source).
    pub async fn whoami(&self) -> Result<UserInfo, kube::Error> {
        Api::<SelfSubjectReview>::all(self.0.clone())
            .create(&PostParams::default(), &SelfSubjectReview::default())
            .await
            .map(|r| r.status.and_then(|s| s.user_info).unwrap_or_default())
    }

    /// What the viewer may do in `namespace`, to find the objects shared
    /// with them by name. It discovers, it never authorizes: the `get`
    /// that follows is what the apiserver decides on.
    pub async fn own_rules(
        &self,
        namespace: &str,
    ) -> Result<SubjectRulesReviewStatus, kube::Error> {
        let review = SelfSubjectRulesReview {
            spec: SelfSubjectRulesReviewSpec {
                namespace: Some(namespace.to_owned()),
            },
            ..SelfSubjectRulesReview::default()
        };
        Api::<SelfSubjectRulesReview>::all(self.0.clone())
            .create(&PostParams::default(), &review)
            .await
            .map(|r| r.status.unwrap_or_default())
    }
}

/// The events listed in a workspace namespace, before the 50 most recent
/// are kept (`dashboard::recent_events`). Events live an hour: a namespace
/// rarely holds more.
const EVENT_PAGE: u32 = 250;

/// The workspace reads (RFC 0009 §5.1, threat T4), as the viewer, in the
/// namespace computed from their token. The token would allow much more in
/// their namespace (patch, delete, secrets, any log): the limit is here,
/// the RFC's five reads and nothing else.
///
/// ```compile_fail
/// fn escape(c: portal_http::relay::WorkspaceClient) -> kube::Client { c.0 }
/// ```
pub struct WorkspaceClient(kube::Client);

/// The hardening's own objects, mounted by Che in every workspace
/// (weebo-si-hardening `registry_envtest.rs`, RFC 0016 [R3]).
pub const MOUNTED_CONFIG: &str = "hardening.weebo.io/managed-by=weebo-si-operator,controller.devfile.io/mount-to-devworkspace=true";

impl WorkspaceClient {
    pub fn for_viewer(source: &dyn ClientSource, viewer: &Viewer) -> Result<Self, ClientError> {
        source.client_for(viewer).map(|c| Self(counted(c)))
    }

    /// One page (100) of the `DevWorkspace`s of `namespace`.
    pub async fn list_devworkspaces(
        &self,
        namespace: &str,
    ) -> Result<ObjectList<DevWorkspace>, kube::Error> {
        Api::<DevWorkspace>::namespaced(self.0.clone(), namespace)
            .list(&ListParams::default().limit(PAGE))
            .await
    }

    /// One page (250) of the events of `namespace`.
    pub async fn list_events(&self, namespace: &str) -> Result<ObjectList<Event>, kube::Error> {
        Api::<Event>::namespaced(self.0.clone(), namespace)
            .list(&ListParams::default().limit(EVENT_PAGE))
            .await
    }

    /// RFC 0016 §4.2: whether `namespace` holds a configuration the
    /// hardening mounts in its workspaces (`registry-config`'s copies carry
    /// both labels). One object at most, its presence only: never its
    /// content (T4).
    pub async fn has_mounted_config(&self, namespace: &str) -> Result<bool, kube::Error> {
        let list =
            Api::<k8s_openapi::api::core::v1::ConfigMap>::namespaced(self.0.clone(), namespace)
                .list_metadata(&ListParams::default().labels(MOUNTED_CONFIG).limit(1))
                .await?;
        Ok(!list.items.is_empty())
    }

    /// The `WorkspaceUsage` of `namespace` (RFC 0009 §6.2), written by the
    /// operator; readable by its owner through weebo-si's `user-app`.
    pub async fn get_usage(&self, namespace: &str) -> Result<WorkspaceUsage, kube::Error> {
        Api::<WorkspaceUsage>::namespaced(self.0.clone(), namespace)
            .get(USAGE_NAME)
            .await
    }

    /// One page (100) of the pods of one workspace: those labelled with its
    /// `devworkspace_id` (`id`, a DNS label checked by the caller).
    pub async fn list_workspace_pods(
        &self,
        namespace: &str,
        id: &str,
    ) -> Result<ObjectList<Pod>, kube::Error> {
        Api::<Pod>::namespaced(self.0.clone(), namespace)
            .list(
                &ListParams::default()
                    .labels(&format!("{WORKSPACE_ID_LABEL}={id}"))
                    .limit(PAGE),
            )
            .await
    }

    /// The last `lines` lines of the clone init container of `pod`, at most
    /// [`MAX_BYTES`] (threats T5, T7). No container name is taken: `None`
    /// unless `pod` carries the workspace's label `id` **and** has
    /// [`CLONE_CONTAINER`] among its init containers; a main container is
    /// never read.
    pub async fn tail_init_log(
        &self,
        namespace: &str,
        pod: &Pod,
        id: &str,
        lines: u32,
    ) -> Result<Option<RawLog>, LogError> {
        let ours = pod.labels().get(WORKSPACE_ID_LABEL).map(String::as_str) == Some(id);
        let clones = pod
            .spec
            .iter()
            .flat_map(|s| s.init_containers.iter().flatten())
            .any(|c| c.name == CLONE_CONTAINER);
        if !ours || !clones {
            return Ok(None);
        }
        let params = LogParams {
            container: Some(CLONE_CONTAINER.to_owned()),
            tail_lines: Some(i64::from(lines)),
            limit_bytes: Some(i64::try_from(MAX_BYTES).unwrap_or(i64::MAX)),
            ..LogParams::default()
        };
        let stream = Api::<Pod>::namespaced(self.0.clone(), namespace)
            .log_stream(&pod.name_any(), &params)
            .await
            .map_err(LogError::Kube)?;
        // One byte past the bound tells `RawLog` the end was cut.
        let mut bytes = Vec::new();
        stream
            .take(
                u64::try_from(MAX_BYTES)
                    .unwrap_or(u64::MAX)
                    .saturating_add(1),
            )
            .read_to_end(&mut bytes)
            .await
            .map_err(LogError::Read)?;
        Ok(Some(RawLog::new(bytes)))
    }
}

/// Reading a log failed: refused or absent (the apiserver), or cut short.
#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("apiserver: {0}")]
    Kube(kube::Error),
    #[error("reading the log: {0}")]
    Read(std::io::Error),
}
