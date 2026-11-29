//! T14 (envtest half): the `ResourceQuota` weebo-si lays on a team
//! namespace (`count/components.catalog.weebo.io`) makes the apiserver
//! refuse the Component past the quota. envtest has no quota controller:
//! the usage it would compute is written by hand, the admission check is
//! the apiserver's own. The real count is §6.P on the cluster.

use k8s_openapi::api::core::v1::{Namespace, ResourceQuota};
use kube::Api;
use kube::api::{Patch, PatchParams, PostParams};
use serde_json::json;
use testkit::envtest::EnvTestCluster;
use testkit::world::{IMAGE, declare};

#[tokio::test]
async fn past_the_team_quota_the_apiserver_refuses() {
    let cluster = EnvTestCluster::start().await;
    let admin = cluster.client();
    let ns: Namespace =
        serde_json::from_value(json!({ "metadata": { "name": "team-weebo" } })).unwrap();
    Api::<Namespace>::all(admin.clone())
        .create(&PostParams::default(), &ns)
        .await
        .unwrap();
    let quotas: Api<ResourceQuota> = Api::namespaced(admin.clone(), "team-weebo");
    let quota: ResourceQuota = serde_json::from_value(json!({
        "metadata": { "name": "catalog" },
        "spec": { "hard": { "count/components.catalog.weebo.io": "1" } }
    }))
    .unwrap();
    quotas.create(&PostParams::default(), &quota).await.unwrap();
    // What the quota controller would write once one Component exists.
    quotas
        .patch_status(
            "catalog",
            &PatchParams::default(),
            &Patch::Merge(json!({ "status": {
                "hard": { "count/components.catalog.weebo.io": "1" },
                "used": { "count/components.catalog.weebo.io": "1" }
            } })),
        )
        .await
        .unwrap();
    let c: catalog_api::Component = serde_json::from_value(json!({
        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "Component",
        "metadata": { "name": "one-too-many" },
        "spec": { "locations": [{ "forge": "forgejo", "slug": IMAGE }] }
    }))
    .unwrap();
    let err = Api::<catalog_api::Component>::namespaced(admin.clone(), "team-weebo")
        .create(&PostParams::default(), &c)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, kube::Error::Api(s) if s.code == 403 && s.message.contains("exceeded quota")),
        "{err:?}"
    );
    // Under the quota, a declaration goes through.
    quotas
        .patch_status(
            "catalog",
            &PatchParams::default(),
            &Patch::Merge(
                json!({ "status": { "used": { "count/components.catalog.weebo.io": "0" } } }),
            ),
        )
        .await
        .unwrap();
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;
}
