//! RFC 0009 phase 3, portal side, end to end in envtest: the
//! `WorkspaceUsage` the operator writes in `dev-ws-max` is read **with the
//! viewer's identity** (the `RoleBinding` weebo-si's `user-app` lays), and
//! dated by the `longhorn` beat of the index.
//! - §6.P.4: the volume at 93 % → `workspace-volume` « à surveiller »,
//!   before anything fails; the quotas on the detail page;
//! - §4.3: a `longhorn` beat older than an hour → « inconnu »; §4.1: no
//!   `longhorn` beat (the operator's feature off) → no filling, no check;
//! - T1: another user sees none of it; the portal's account reads no
//!   `WorkspaceUsage` (it has no right of its own).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::collections::BTreeMap;

use catalog_api::{CatalogIndex, INDEX_NAME, USAGE_NAME, WorkspaceUsage};
use common::{TestClients, dashboard, json, portal_with};
use jiff::{SignedDuration, Timestamp};
use k8s_openapi::api::authorization::v1::{
    ResourceAttributes, SubjectAccessReview, SubjectAccessReviewSpec,
};
use k8s_openapi::api::core::v1::ConfigMap;
use kube::api::{ObjectMeta, Patch, PatchParams, PostParams};
use kube::{Api, Client};
use portal_http::dashboard::DevWorkspace;
use testkit::envtest::EnvTestCluster;
use testkit::oidc::FakeIssuer;
use testkit::world::{MAX, MOBILE, READERS, phase2, workspaces};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";

async fn beat(admin: &Client, longhorn: Option<Timestamp>) {
    let mut heartbeat = BTreeMap::from([("argocd".to_owned(), Timestamp::now())]);
    if let Some(at) = longhorn {
        heartbeat.insert("longhorn".to_owned(), at);
    }
    let data = CatalogIndex {
        team_namespaces: vec![],
        heartbeat,
        resync_seconds: 600,
    }
    .to_data()
    .unwrap();
    let cm = ConfigMap {
        metadata: ObjectMeta {
            name: Some(INDEX_NAME.into()),
            ..Default::default()
        },
        data: Some(data),
        ..Default::default()
    };
    Api::<ConfigMap>::namespaced(admin.clone(), "catalog-public")
        .patch(
            INDEX_NAME,
            &PatchParams::apply("test").force(),
            &Patch::Apply(&cm),
        )
        .await
        .unwrap();
}

/// What the operator's pass writes ([R4], [R5]); its own test is
/// `adapters-outbound/tests/usage_pass.rs`.
async fn usage(admin: &Client) {
    let api = Api::<WorkspaceUsage>::namespaced(admin.clone(), "dev-ws-max");
    let u: WorkspaceUsage = serde_json::from_value(serde_json::json!({
        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "WorkspaceUsage",
        "metadata": { "name": USAGE_NAME }, "spec": {}
    }))
    .unwrap();
    api.create(&PostParams::default(), &u).await.unwrap();
    api.patch_status(
        USAGE_NAME,
        &PatchParams::default(),
        &Patch::Merge(serde_json::json!({ "status": {
            "volumes": [{ "pvc": "storage-workspace3c4d", "size": 10_737_418_240_u64,
                          "percent": 93 }],
            "quota": [{ "resource": "requests.storage", "used": "20Gi", "hard": "100Gi" },
                      { "resource": "pods", "used": "0", "hard": "20" }] } })),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn the_volume_and_quotas_are_read_with_my_identity_and_dated_by_the_beat() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    workspaces(&cluster).await;
    let admin = cluster.client();
    let dw: DevWorkspace = serde_json::from_value(serde_json::json!({
        "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspace",
        "metadata": { "name": "weebo-dotfiles-che" }, "spec": { "started": true }
    }))
    .unwrap();
    let dws = Api::<DevWorkspace>::namespaced(admin.clone(), "dev-ws-max");
    dws.create(&PostParams::default(), &dw).await.unwrap();
    dws.patch_status(
        "weebo-dotfiles-che",
        &PatchParams::default(),
        &Patch::Merge(serde_json::json!({ "status": {
            "phase": "Running", "devworkspaceId": "workspace3c4d" } })),
    )
    .await
    .unwrap();
    usage(&admin).await;
    beat(&admin, Some(Timestamp::now())).await;

    let mut clients = TestClients::default();
    clients.0.insert(
        MAX_MAIL.into(),
        cluster.client_as_user(MAX, &[READERS]).await.unwrap(),
    );
    clients.0.insert(
        MOBILE_MAIL.into(),
        cluster.client_as_user(MOBILE, &[READERS]).await.unwrap(),
    );
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;

    // §6.P.4: the same volume, before any failure → « à surveiller ».
    let list = json(portal.get("/api/v1/me/workspaces", Some(&max)).await).await;
    let w = &list["items"][0];
    assert_eq!(w["volume"]["percent"], 93);
    assert_eq!(w["volume"]["size"], 10_737_418_240_u64);
    let volume = w["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "workspace-volume")
        .unwrap();
    assert_eq!(volume["value"], "watch");
    assert_eq!(volume["reason"], "AlmostFull");
    let detail = json(
        portal
            .get("/api/v1/me/workspaces/weebo-dotfiles-che", Some(&max))
            .await,
    )
    .await;
    assert_eq!(detail["quota"][0]["resource"], "requests.storage");
    assert_eq!(detail["quota"][0]["used"], "20Gi");

    // T1: mobile reads its own namespace only: no usage there, none of max's.
    let theirs = json(portal.get("/api/v1/me/workspaces", Some(&mobile)).await).await;
    assert!(!theirs.to_string().contains("storage-workspace3c4d"));
    let direct = Api::<WorkspaceUsage>::namespaced(
        cluster.client_as_user(MOBILE, &[READERS]).await.unwrap(),
        "dev-ws-max",
    )
    .get(USAGE_NAME)
    .await;
    assert!(
        matches!(direct, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{direct:?}"
    );

    // §4.3: a beat older than an hour → « inconnu », nothing else changes.
    beat(
        &admin,
        Some(
            Timestamp::now()
                .checked_sub(SignedDuration::from_mins(61))
                .unwrap(),
        ),
    )
    .await;
    let stale = json(
        portal
            .get("/api/v1/me/workspaces/weebo-dotfiles-che", Some(&max))
            .await,
    )
    .await;
    assert_eq!(stale["workspace"]["volume"], serde_json::Value::Null);
    assert_eq!(stale["quota"], serde_json::Value::Null);
    assert_eq!(stale["workspace"]["state"], "running");
    let names = |w: &serde_json::Value| -> Vec<String> {
        w["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(names(&stale["workspace"]).contains(&"workspace-volume".to_owned()));
    // §4.1: the feature off (no beat) → no filling and no check at all.
    beat(&admin, None).await;
    let off = json(
        portal
            .get("/api/v1/me/workspaces/weebo-dotfiles-che", Some(&max))
            .await,
    )
    .await;
    assert_eq!(off["workspace"]["volume"], serde_json::Value::Null);
    assert!(!names(&off["workspace"]).contains(&"workspace-volume".to_owned()));

    // The portal's own account reads no WorkspaceUsage, anywhere.
    for ns in ["", "dev-ws-max"] {
        let review = SubjectAccessReview {
            spec: SubjectAccessReviewSpec {
                user: Some("system:serviceaccount:portal:portal".into()),
                groups: Some(vec![
                    "system:serviceaccounts".into(),
                    "system:serviceaccounts:portal".into(),
                ]),
                resource_attributes: Some(ResourceAttributes {
                    verb: Some("get".into()),
                    group: Some("catalog.weebo.io".into()),
                    resource: Some("workspaceusages".into()),
                    namespace: (!ns.is_empty()).then(|| ns.into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };
        let allowed = Api::<SubjectAccessReview>::all(admin.clone())
            .create(&PostParams::default(), &review)
            .await
            .unwrap()
            .status
            .unwrap()
            .allowed;
        assert!(!allowed, "{ns}");
    }
}
