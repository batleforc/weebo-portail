//! Lot 0 proof: envtest starts, and an impersonated user who holds no
//! right is refused by the apiserver (RBAC), while the admin is not.

use k8s_openapi::api::core::v1::ConfigMap;
use kube::Api;
use kube::api::ListParams;
use testkit::envtest::EnvTestCluster;

#[tokio::test]
async fn a_user_without_rights_gets_forbidden() {
    let cluster = EnvTestCluster::start().await;

    // Control: the same request as admin succeeds, so the 403 below is RBAC.
    let admin: Api<ConfigMap> = Api::namespaced(cluster.client(), "default");
    admin.list(&ListParams::default()).await.unwrap();

    let client = cluster
        .client_as_user("labsso:nobody@example.com", &["labsso:weebo_user"])
        .await
        .unwrap();
    let as_user: Api<ConfigMap> = Api::namespaced(client, "default");
    let err = as_user.list(&ListParams::default()).await.unwrap_err();
    match err {
        kube::Error::Api(status) => {
            assert_eq!(status.code, 403, "{status:?}");
            assert_eq!(status.reason, "Forbidden", "{status:?}");
        }
        other => panic!("expected Forbidden, got {other:?}"),
    }
}
