//! Real `kube-apiserver` + `etcd` through the kit's envtest harness, with
//! the CRDs of `deploy/crd/` installed. The kit finds the control-plane
//! binaries in `KUBEBUILDER_ASSETS` (set by the Taskfile, `task test`).

use std::ops::Deref;
use std::path::Path;

use kube::Client;
use kube::config::{KubeConfigOptions, KubeconfigError};

pub struct EnvTestCluster(weebo_kit_testkit::envtest::EnvTestCluster);

/// Why an impersonating client could not be built.
#[derive(Debug, thiserror::Error)]
pub enum ImpersonateError {
    #[error("envtest kubeconfig: {0}")]
    Kubeconfig(#[from] KubeconfigError),
    #[error("impersonating client: {0}")]
    Client(#[from] kube::Error),
}

impl EnvTestCluster {
    /// Panics on any setup failure (the kit's choice): a broken harness
    /// fails loudly at the call site.
    pub async fn start() -> Self {
        let crd_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/crd");
        Self(weebo_kit_testkit::envtest::EnvTestCluster::start(&crd_dir).await)
    }

    /// A client acting as the user `user` in `groups` (`Impersonate-User`,
    /// `Impersonate-Group`), built from the kit's admin kubeconfig: it gets
    /// exactly what RBAC grants that identity. Stands in for per-user OIDC
    /// tokens, which envtest has no issuer for. The apiserver adds
    /// `system:authenticated` itself.
    pub async fn client_as_user(
        &self,
        user: &str,
        groups: &[&str],
    ) -> Result<Client, ImpersonateError> {
        let mut config =
            kube::Config::from_custom_kubeconfig(self.kubeconfig(), &KubeConfigOptions::default())
                .await?;
        config.auth_info.impersonate = Some(user.to_owned());
        config.auth_info.impersonate_groups =
            Some(groups.iter().map(|g| (*g).to_owned()).collect());
        Ok(Client::try_from(config)?)
    }
}

/// `client()`, `kubeconfig()`, `write_kubeconfig()` of the kit.
impl Deref for EnvTestCluster {
    type Target = weebo_kit_testkit::envtest::EnvTestCluster;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
