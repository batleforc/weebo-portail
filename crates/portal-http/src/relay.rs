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
use catalog_api::{Component, Resource};
use k8s_openapi::api::authorization::v1::{
    SelfSubjectRulesReview, SelfSubjectRulesReviewSpec, SubjectRulesReviewStatus,
};
use k8s_openapi::api::core::v1::ConfigMap;
use kube::api::{Api, ListParams, ObjectList, PostParams};
use portal_auth::Viewer;
use secrecy::SecretString;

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
