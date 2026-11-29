//! The phase 1 pass against a real apiserver, **as the operator's account**
//! with the chart's RBAC: the chart grants what the pass needs, and the
//! pass writes the bricks where they belong and beats in the index.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use std::time::Duration;

use catalog_adapters_outbound::{ArgoApplications, KubeCatalog};
use catalog_api::{CatalogIndex, INDEX_NAME, Resource};
use catalog_application::CatalogPass;
use catalog_domain::ArgocdSettings;
use k8s_openapi::api::core::v1::{ConfigMap, Namespace};
use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
use kube::api::{
    Api, ApiResource, DeleteParams, DynamicObject, GroupVersionKind, ListParams, PostParams,
};
use kube::{Client, ResourceExt};
use testkit::chart::{apply_rbac, render};
use testkit::envtest::EnvTestCluster;

const OPERATOR: &str = "system:serviceaccount:portal:catalog-operator";
const SA_GROUPS: &[&str] = &["system:serviceaccounts", "system:serviceaccounts:portal"];

/// A minimal `applications.argoproj.io`: envtest has no Argo CD.
async fn install_application_crd(admin: &Client) {
    let crd: CustomResourceDefinition = serde_json::from_value(serde_json::json!({
        "apiVersion": "apiextensions.k8s.io/v1",
        "kind": "CustomResourceDefinition",
        "metadata": { "name": "applications.argoproj.io" },
        "spec": {
            "group": "argoproj.io",
            "names": { "kind": "Application", "plural": "applications", "singular": "application" },
            "scope": "Namespaced",
            "versions": [{
                "name": "v1alpha1", "served": true, "storage": true,
                "schema": { "openAPIV3Schema": { "type": "object", "x-kubernetes-preserve-unknown-fields": true } }
            }]
        }
    }))
    .unwrap();
    Api::<CustomResourceDefinition>::all(admin.clone())
        .create(&PostParams::default(), &crd)
        .await
        .unwrap();
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "argoproj.io",
        "v1alpha1",
        "Application",
    ));
    let apps: Api<DynamicObject> = Api::namespaced_with(admin.clone(), "argocd", &ar);
    for _ in 0..50 {
        if apps.list(&ListParams::default()).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the Application CRD never became served");
}

async fn application(
    admin: &Client,
    name: &str,
    labels: serde_json::Value,
    sync: &str,
    health: &str,
) {
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "argoproj.io",
        "v1alpha1",
        "Application",
    ));
    let app: DynamicObject = serde_json::from_value(serde_json::json!({
        "apiVersion": "argoproj.io/v1alpha1", "kind": "Application",
        "metadata": { "name": name, "labels": labels },
        "spec": {},
        "status": { "sync": { "status": sync }, "health": { "status": health } }
    }))
    .unwrap();
    Api::<DynamicObject>::namespaced_with(admin.clone(), "argocd", &ar)
        .create(&PostParams::default(), &app)
        .await
        .unwrap();
}

fn pass(client: &Client) -> CatalogPass<ArgoApplications, KubeCatalog> {
    CatalogPass::new(
        ArgoApplications::new(client.clone(), "argocd"),
        KubeCatalog::new(
            client.clone(),
            "catalog-public".into(),
            "catalog-unclaimed".into(),
        ),
        ArgocdSettings {
            namespace: "argocd".into(),
            url: "https://argo.weebo.poc".into(),
        },
        600,
    )
}

fn names(list: &[Resource]) -> Vec<String> {
    let mut n: Vec<String> = list.iter().map(ResourceExt::name_any).collect();
    n.sort();
    n
}

#[tokio::test]
async fn the_operator_writes_bricks_and_beats_with_the_chart_rights() {
    let cluster = EnvTestCluster::start().await;
    let admin = cluster.client();
    let ns: Api<Namespace> = Api::all(admin.clone());
    for (name, team) in [
        ("portal", false),
        ("catalog-public", false),
        ("catalog-unclaimed", false),
        ("argocd", false),
        ("team-weebo", true),
    ] {
        let mut n: Namespace =
            serde_json::from_value(serde_json::json!({ "metadata": { "name": name } })).unwrap();
        if team {
            n.labels_mut()
                .insert("platform.weebo.io/team".into(), "weebo".into());
        }
        ns.create(&PostParams::default(), &n).await.unwrap();
    }
    apply_rbac(&admin, &render(&[]).unwrap()).await.unwrap();
    install_application_crd(&admin).await;
    application(
        &admin,
        "auth",
        serde_json::json!({ "catalog.weebo.io/visibility": "public" }),
        "Synced",
        "Healthy",
    )
    .await;
    application(&admin, "eclipse-che", serde_json::json!({ "catalog.weebo.io/visibility": "public", "catalog.weebo.io/owner": "weebo" }), "OutOfSync", "Healthy").await;
    application(
        &admin,
        "che-user-batleforc-test",
        serde_json::json!({}),
        "OutOfSync",
        "Degraded",
    )
    .await;

    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let report = pass(&operator)
        .run("2026-11-29T21:00:00Z".parse().unwrap())
        .await;
    assert!(
        report.source_ok && report.index_written && report.errors.is_empty(),
        "{report:?}"
    );

    let public: Api<Resource> = Api::namespaced(admin.clone(), "catalog-public");
    let unclaimed: Api<Resource> = Api::namespaced(admin.clone(), "catalog-unclaimed");
    assert_eq!(
        names(&public.list(&ListParams::default()).await.unwrap().items),
        ["auth", "eclipse-che"]
    );
    assert_eq!(
        names(&unclaimed.list(&ListParams::default()).await.unwrap().items),
        ["che-user-batleforc-test"]
    );
    let che = public.get("eclipse-che").await.unwrap();
    assert_eq!(che.spec.sync.as_deref(), Some("OutOfSync"));
    assert_eq!(che.spec.owner, "weebo");
    assert_eq!(
        che.labels()
            .get("app.kubernetes.io/managed-by")
            .map(String::as_str),
        Some("catalog-operator")
    );

    let index = Api::<ConfigMap>::namespaced(admin.clone(), "catalog-public")
        .get(INDEX_NAME)
        .await
        .unwrap();
    let index = CatalogIndex::from_data(&index.data.unwrap()).unwrap();
    assert_eq!(index.team_namespaces, ["team-weebo"]);
    assert_eq!(
        index.heartbeat["argocd"],
        "2026-11-29T21:00:00Z".parse().unwrap()
    );

    // An Application deleted: its brick goes at the next pass; the beat moves.
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "argoproj.io",
        "v1alpha1",
        "Application",
    ));
    Api::<DynamicObject>::namespaced_with(admin.clone(), "argocd", &ar)
        .delete("auth", &DeleteParams::default())
        .await
        .unwrap();
    let report = pass(&operator)
        .run("2026-11-29T21:10:00Z".parse().unwrap())
        .await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(
        names(&public.list(&ListParams::default()).await.unwrap().items),
        ["eclipse-che"]
    );
    let index = Api::<ConfigMap>::namespaced(admin, "catalog-public")
        .get(INDEX_NAME)
        .await
        .unwrap();
    let index = CatalogIndex::from_data(&index.data.unwrap()).unwrap();
    assert_eq!(
        index.heartbeat["argocd"],
        "2026-11-29T21:10:00Z".parse().unwrap()
    );
}
