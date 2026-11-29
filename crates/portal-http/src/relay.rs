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
use catalog_api::{CatalogBuild, Component, Resource, USAGE_NAME, WorkspaceUsage};
use k8s_openapi::api::authorization::v1::{
    SelfSubjectRulesReview, SelfSubjectRulesReviewSpec, SubjectRulesReviewStatus,
};
use k8s_openapi::api::core::v1::{ConfigMap, Event};
use kube::api::{Api, ListParams, ObjectList, PostParams};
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

/// Reads only, as the viewer.
pub struct KubeClient(kube::Client);

impl KubeClient {
    pub fn for_viewer(source: &dyn ClientSource, viewer: &Viewer) -> Result<Self, ClientError> {
        source.client_for(viewer).map(Self)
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
/// their namespace (patch, delete, secrets): the limit is here. Three of
/// the RFC's five reads; `list_workspace_pods` and `tail_init_log` (lot 9)
/// join with the checks that guard them.
///
/// ```compile_fail
/// fn escape(c: portal_http::relay::WorkspaceClient) -> kube::Client { c.0 }
/// ```
pub struct WorkspaceClient(kube::Client);

impl WorkspaceClient {
    pub fn for_viewer(source: &dyn ClientSource, viewer: &Viewer) -> Result<Self, ClientError> {
        source.client_for(viewer).map(Self)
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

    /// The `WorkspaceUsage` of `namespace` (RFC 0009 §6.2), written by the
    /// operator; readable by its owner through weebo-si's `user-app`.
    pub async fn get_usage(&self, namespace: &str) -> Result<WorkspaceUsage, kube::Error> {
        Api::<WorkspaceUsage>::namespaced(self.0.clone(), namespace)
            .get(USAGE_NAME)
            .await
    }
}
