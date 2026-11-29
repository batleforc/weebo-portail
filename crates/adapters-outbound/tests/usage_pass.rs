//! RFC 0009 phase 3 against a real apiserver, **as the operator's account**
//! with the chart's RBAC (`operator.workspaceUsage.enabled`): Longhorn
//! volumes (reduced CRD) and a `ResourceQuota` become one `WorkspaceUsage`
//! per workspace namespace; its owner reads it with their own identity,
//! through the `RoleBinding` weebo-si's `user-app` lays, another user
//! cannot. Written on change only (V4); off, every one is swept (T9).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use catalog_adapters_outbound::usage::KubeUsage;
use catalog_api::{USAGE_NAME, WorkspaceUsage};
use catalog_application::usage::UsagePass;
use k8s_openapi::api::core::v1::{Namespace, ResourceQuota};
use kube::api::{
    Api, ApiResource, DynamicObject, GroupVersionKind, ListParams, Patch, PatchParams, PostParams,
};
use kube::{Client, ResourceExt};
use serde_json::json;
use testkit::chart::{apply_rbac, render};
use testkit::crds::install_longhorn;
use testkit::envtest::EnvTestCluster;
use testkit::world::{MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, phase2, workspaces};

/// A Longhorn volume of 10 Gio, `actual` bytes allocated, bound to `pvc`.
async fn volume(admin: &Client, name: &str, bound: Option<(&str, &str)>, actual: u64) {
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk("longhorn.io", "v1beta2", "Volume"));
    let api: Api<DynamicObject> = Api::namespaced_with(admin.clone(), "longhorn", &ar);
    let v: DynamicObject = serde_json::from_value(json!({
        "apiVersion": "longhorn.io/v1beta2", "kind": "Volume",
        "metadata": { "name": name }, "spec": { "size": "10737418240" }
    }))
    .unwrap();
    api.create(&PostParams::default(), &v).await.unwrap();
    let k8s = bound.map_or(
        json!({}),
        |(ns, pvc)| json!({ "namespace": ns, "pvcName": pvc, "pvName": name }),
    );
    api.patch_status(
        name,
        &PatchParams::default(),
        &Patch::Merge(json!({ "status": { "actualSize": actual, "kubernetesStatus": k8s } })),
    )
    .await
    .unwrap();
}

/// RFC 0009 [R5]: `weebo-quota`, `requests.storage: 20Gi/100Gi`, `pods: 0/20`
/// (no quota controller in envtest: `used` is written by hand).
async fn quota(admin: &Client, ns: &str) {
    let api: Api<ResourceQuota> = Api::namespaced(admin.clone(), ns);
    let q: ResourceQuota = serde_json::from_value(json!({
        "metadata": { "name": "weebo-quota" },
        "spec": { "hard": { "requests.storage": "100Gi", "pods": "20" } }
    }))
    .unwrap();
    api.create(&PostParams::default(), &q).await.unwrap();
    api.patch_status(
        "weebo-quota",
        &PatchParams::default(),
        &Patch::Merge(json!({ "status": {
            "hard": { "requests.storage": "100Gi", "pods": "20" },
            "used": { "requests.storage": "20Gi", "pods": "0" } } })),
    )
    .await
    .unwrap();
}

fn all(client: &Client) -> Api<WorkspaceUsage> {
    Api::all(client.clone())
}

#[tokio::test]
async fn the_operator_writes_one_usage_per_workspace_namespace_read_by_its_owner_only() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    workspaces(&cluster).await;
    let admin = cluster.client();
    install_longhorn(&admin).await.unwrap();
    let ns: Namespace =
        serde_json::from_value(json!({ "metadata": { "name": "longhorn" } })).unwrap();
    Api::<Namespace>::all(admin.clone())
        .create(&PostParams::default(), &ns)
        .await
        .unwrap();
    apply_rbac(
        &admin,
        &render(&[
            "operator.forgejoCr.enabled=true",
            "operator.workspaceUsage.enabled=true",
        ])
        .unwrap(),
    )
    .await
    .unwrap();
    // [R4]: 10 030 194 688 bytes of 10 Gio, the volume of §6.P.4.
    volume(
        &admin,
        "pvc-full",
        Some(("dev-ws-max", "storage-workspace3c4d")),
        10_030_194_688,
    )
    .await;
    volume(&admin, "pvc-team", Some(("team-weebo", "data")), 1).await;
    volume(&admin, "pvc-free", None, 0).await;
    quota(&admin, "dev-ws-max").await;

    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let store = || KubeUsage::new(operator.clone(), "longhorn".into());
    let r = UsagePass::new(store(), true).run().await;
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.beat);
    assert_eq!(r.writes, 2, "dev-ws-max and dev-ws-mobile-test");
    let written = all(&admin).list(&ListParams::default()).await.unwrap();
    let mut where_: Vec<String> = written
        .items
        .iter()
        .map(|u| format!("{}/{}", u.namespace().unwrap(), u.name_any()))
        .collect();
    where_.sort();
    assert_eq!(where_, ["dev-ws-max/usage", "dev-ws-mobile-test/usage"]);

    // The owner reads it with their identity (user-app's RoleBinding).
    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let mine = Api::<WorkspaceUsage>::namespaced(as_max, "dev-ws-max")
        .get(USAGE_NAME)
        .await
        .unwrap();
    let status = mine.status.unwrap();
    assert_eq!(status.volumes.len(), 1, "the team's volume is not hers");
    assert_eq!(status.volumes[0].pvc, "storage-workspace3c4d");
    assert_eq!(status.volumes[0].percent, 93);
    let storage = status
        .quota
        .iter()
        .find(|q| q.resource == "requests.storage")
        .unwrap();
    assert_eq!(
        (storage.used.as_str(), storage.hard.as_str()),
        ("20Gi", "100Gi")
    );
    // Another user cannot (T1 of RFC 0009 for this object).
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let theirs = Api::<WorkspaceUsage>::namespaced(as_mobile, "dev-ws-max")
        .get(USAGE_NAME)
        .await;
    assert!(
        matches!(theirs, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{theirs:?}"
    );

    // V4: an unchanged pass writes nothing.
    let before = all(&admin).list(&ListParams::default()).await.unwrap();
    let r = UsagePass::new(store(), true).run().await;
    assert_eq!((r.writes, r.deletes, r.errors.len()), (0, 0, 0));
    let after = all(&admin).list(&ListParams::default()).await.unwrap();
    let versions = |l: &kube::api::ObjectList<WorkspaceUsage>| {
        l.items
            .iter()
            .map(|u| (u.namespace(), u.resource_version()))
            .collect::<Vec<_>>()
    };
    assert_eq!(versions(&after), versions(&before));

    // T9: feature off, then a pass (the restart) → no WorkspaceUsage left.
    let r = UsagePass::new(store(), false).run().await;
    assert_eq!((r.beat, r.deletes), (false, 2));
    assert!(
        all(&admin)
            .list(&ListParams::default())
            .await
            .unwrap()
            .items
            .is_empty()
    );
}
