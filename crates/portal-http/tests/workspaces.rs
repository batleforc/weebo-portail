//! RFC 0009 phases 1 and 2, end to end in envtest: `DevWorkspace`s and
//! events in two workspace namespaces, read by the portal **with each
//! viewer's identity** (the apiserver sees the user, the test harness
//! stands in for their OIDC token).
//! - §6.P.1: the portal shows what the user's own client lists, same states;
//! - §6.P.2: `FailedMount` in the message → `volume-mount-failed`, raw message under it;
//! - §6.P.5: a stopped workspace's button is Che's start page, and no
//!   `DevWorkspace` was changed by the portal (same `resourceVersion`);
//! - §6.P.6, T1, T10: another user's workspace → `404`, its message nowhere;
//! - §6.P.7: the portal's account may not `get pods/log`, anywhere;
//! - T4: the user's token may patch a `DevWorkspace`, the portal did not;
//! - T6: a hostile message comes back as data, unchanged;
//! - T8: a `mainUrl` off Che's host gives Che's start page.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use common::{TestClients, dashboard, json, portal_with};
use jiff::{SignedDuration, Timestamp};
use k8s_openapi::api::authorization::v1::{
    ResourceAttributes, SubjectAccessReview, SubjectAccessReviewSpec,
};
use k8s_openapi::api::core::v1::Event;
use kube::api::{ListParams, Patch, PatchParams, PostParams};
use kube::{Api, Client, ResourceExt};
use portal_http::dashboard::DevWorkspace;
use testkit::envtest::EnvTestCluster;
use testkit::oidc::FakeIssuer;
use testkit::world::{MAX, MOBILE, READERS, phase2, workspaces};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";
const PORTAL: &str = "system:serviceaccount:portal:portal";
const FAILED_MOUNT: &str = include_str!("fixtures/failed-mount-message.txt");
const HOSTILE: &str = "<script>alert(1)</script><img src=x onerror=alert(2)>";

async fn workspace(
    admin: &Client,
    ns: &str,
    name: &str,
    annotations: serde_json::Value,
    status: serde_json::Value,
) {
    let api = Api::<DevWorkspace>::namespaced(admin.clone(), ns);
    let dw: DevWorkspace = serde_json::from_value(serde_json::json!({
        "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspace",
        "metadata": { "name": name, "annotations": annotations },
        "spec": { "started": true, "template": {
            "attributes": { "hardening.weebo.io/network-profiles": "dev-registries" } } }
    }))
    .unwrap();
    api.create(&PostParams::default(), &dw).await.unwrap();
    api.patch_status(
        name,
        &PatchParams::default(),
        &Patch::Merge(serde_json::json!({ "status": status })),
    )
    .await
    .unwrap();
}

async fn event(admin: &Client, ns: &str, pod: &str, reason: &str, message: &str) {
    let e: Event = serde_json::from_value(serde_json::json!({
        "metadata": { "name": format!("{pod}.{reason}").to_lowercase() },
        "involvedObject": { "kind": "Pod", "name": pod, "namespace": ns },
        "reason": reason, "message": message, "type": "Warning",
        "lastTimestamp": Timestamp::now().to_string(),
    }))
    .unwrap();
    Api::<Event>::namespaced(admin.clone(), ns)
        .create(&PostParams::default(), &e)
        .await
        .unwrap();
}

/// `kubectl auth can-i --as=<user>` for the chart's service accounts and
/// for users alike (the groups the apiserver would add).
async fn allowed(
    admin: &Client,
    user: &str,
    verb: &str,
    resource: &str,
    sub: &str,
    ns: &str,
) -> bool {
    let groups: &[&str] = if user.starts_with("system:serviceaccount:") {
        &[
            "system:serviceaccounts",
            "system:serviceaccounts:portal",
            "system:authenticated",
        ]
    } else {
        &[READERS, "system:authenticated"]
    };
    let review = SubjectAccessReview {
        spec: SubjectAccessReviewSpec {
            user: Some(user.into()),
            groups: Some(groups.iter().map(|g| (*g).to_owned()).collect()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some(verb.into()),
                resource: Some(resource.into()),
                subresource: (!sub.is_empty()).then(|| sub.into()),
                namespace: (!ns.is_empty()).then(|| ns.into()),
                group: Some(
                    if resource == "devworkspaces" {
                        "workspace.devfile.io"
                    } else {
                        ""
                    }
                    .into(),
                ),
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    Api::<SubjectAccessReview>::all(admin.clone())
        .create(&PostParams::default(), &review)
        .await
        .unwrap()
        .status
        .unwrap()
        .allowed
}

fn versions(list: &[DevWorkspace]) -> Vec<(String, Option<String>)> {
    list.iter()
        .map(|d| (d.name_any(), d.resource_version()))
        .collect()
}

#[tokio::test]
async fn my_workspaces_are_read_with_my_identity_only() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    workspaces(&cluster).await;
    let admin = cluster.client();
    let long_ago = Timestamp::now()
        .checked_sub(SignedDuration::from_hours(41 * 24))
        .unwrap()
        .to_string();
    workspace(
        &admin,
        "dev-ws-max",
        "weebodevimagekubedock",
        serde_json::json!({}),
        serde_json::json!({ "phase": "Failed", "message": FAILED_MOUNT, "devworkspaceId": "workspace1a2b" }),
    )
    .await;
    workspace(
        &admin,
        "dev-ws-max",
        "weebo-dotfiles-che",
        serde_json::json!({ "hardening.weebo.io/devfile-contract": "current" }),
        serde_json::json!({ "phase": "Running", "devworkspaceId": "workspace3c4d",
                            "mainUrl": "https://cde.dev.weebo.poc/max/weebo-dotfiles-che/3100/" }),
    )
    .await;
    workspace(
        &admin,
        "dev-ws-max",
        "weebo-si",
        serde_json::json!({ "hardening.weebo.io/devfile-contract": "outdated",
                            "hardening.weebo.io/devfile-contract-reason": "contract-older" }),
        serde_json::json!({ "phase": "Stopped", "conditions": [
            { "type": "Started", "status": "False", "lastTransitionTime": long_ago } ] }),
    )
    .await;
    workspace(
        &admin,
        "dev-ws-max",
        "evil",
        serde_json::json!({}),
        serde_json::json!({ "phase": "Running", "message": HOSTILE, "mainUrl": "https://evil.example/" }),
    )
    .await;
    workspace(
        &admin,
        "dev-ws-max",
        "starting",
        serde_json::json!({}),
        serde_json::json!({ "phase": "Starting", "devworkspaceId": "workspace5e6f" }),
    )
    .await;
    event(
        &admin,
        "dev-ws-max",
        "workspace5e6f-7b9c-x2z",
        "FailedMount",
        "MountVolume.MountDevice failed for volume \"pvc-1\"",
    )
    .await;
    workspace(
        &admin,
        "dev-ws-mobile-test",
        "mobile-ws",
        serde_json::json!({}),
        serde_json::json!({ "phase": "Failed", "message": "FailedMount on mobile's volume" }),
    )
    .await;

    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max.clone());
    clients.0.insert(MOBILE_MAIL.into(), as_mobile.clone());
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;
    let before = Api::<DevWorkspace>::namespaced(admin.clone(), "dev-ws-max")
        .list(&ListParams::default())
        .await
        .unwrap();

    // §6.P.1: as many workspaces as the user's own `kubectl get dw`, same states.
    let me = json(portal.get("/api/v1/me", Some(&max)).await).await;
    assert_eq!(me["dashboard"], true);
    let list = json(portal.get("/api/v1/me/workspaces", Some(&max)).await).await;
    assert_eq!(list["namespace"], "dev-ws-max");
    let mut own: Vec<(String, String)> =
        Api::<DevWorkspace>::namespaced(as_max.clone(), "dev-ws-max")
            .list(&ListParams::default())
            .await
            .unwrap()
            .items
            .iter()
            .map(|d| {
                (
                    d.name_any(),
                    d.status.as_ref().unwrap().phase.clone().unwrap(),
                )
            })
            .collect();
    own.sort();
    let shown: Vec<(String, String)> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["name"].as_str().unwrap().to_owned(),
                w["phase"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(shown, own);
    assert_eq!(shown.len(), 5);

    // §6.P.2: the diagnostic, the raw message under it.
    let failed = json(
        portal
            .get("/api/v1/me/workspaces/weebodevimagekubedock", Some(&max))
            .await,
    )
    .await;
    let w = &failed["workspace"];
    assert_eq!(w["state"], "failed");
    assert_eq!(w["message"], FAILED_MOUNT);
    assert_eq!(w["diagnostics"][0]["name"], "volume-mount-failed");
    assert_eq!(w["diagnostics"][0]["source"], "message");
    assert_eq!(w["checks"][0]["name"], "workspace-failed");
    assert_eq!(w["checks"][0]["value"], "todo");
    assert_eq!(failed["requested"]["networkProfiles"][0], "dev-registries");
    // The third source: an event about the workspace's pod.
    let starting = json(
        portal
            .get("/api/v1/me/workspaces/starting", Some(&max))
            .await,
    )
    .await;
    assert_eq!(starting["workspace"]["diagnostics"][0]["source"], "event");
    assert_eq!(starting["events"][0]["reason"], "FailedMount");

    // §6.P.5: stopped → Che's page that starts it; dormant; contract outdated.
    let stopped = json(
        portal
            .get("/api/v1/me/workspaces/weebo-si", Some(&max))
            .await,
    )
    .await;
    let w = &stopped["workspace"];
    assert_eq!(
        w["open"]["url"],
        "https://cde.dev.weebo.poc/dashboard/#/ide/dev-ws-max/weebo-si"
    );
    assert_eq!(w["open"]["kind"], "start");
    assert_eq!(w["checks"][1]["name"], "workspace-dormant");
    assert_eq!(w["checks"][1]["value"], "watch");
    assert_eq!(w["checks"][2]["value"], "todo");
    assert_eq!(stopped["contractReason"], "contract-older");
    let running = json(
        portal
            .get("/api/v1/me/workspaces/weebo-dotfiles-che", Some(&max))
            .await,
    )
    .await;
    assert_eq!(running["workspace"]["open"]["kind"], "ide");
    assert_eq!(
        running["workspace"]["open"]["url"],
        "https://cde.dev.weebo.poc/max/weebo-dotfiles-che/3100/"
    );

    // T8 and T6: off-host mainUrl → Che; the hostile message, as data.
    let evil = json(portal.get("/api/v1/me/workspaces/evil", Some(&max)).await).await;
    assert_eq!(evil["workspace"]["open"]["kind"], "start");
    assert_eq!(
        evil["workspace"]["open"]["url"],
        "https://cde.dev.weebo.poc/dashboard/#/ide/dev-ws-max/evil"
    );
    assert_eq!(evil["workspace"]["message"], HOSTILE);

    // §6.P.6, T1, T10: max's workspace asked by mobile → 404, nothing of it.
    let res = portal
        .get("/api/v1/me/workspaces/weebodevimagekubedock", Some(&mobile))
        .await;
    assert_eq!(res.status(), 404);
    let body = json(res).await.to_string();
    assert!(
        !body.contains("FailedMount") && !body.contains("pvc-"),
        "{body}"
    );
    let theirs = json(portal.get("/api/v1/me/workspaces", Some(&mobile)).await).await;
    assert_eq!(theirs["namespace"], "dev-ws-mobile-test");
    assert_eq!(theirs["items"].as_array().unwrap().len(), 1);
    assert_eq!(theirs["items"][0]["name"], "mobile-ws");
    let direct = Api::<DevWorkspace>::namespaced(as_mobile, "dev-ws-max")
        .list(&ListParams::default())
        .await;
    assert!(
        matches!(direct, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{direct:?}"
    );

    // §6.P.5 and T4: the token may patch a DevWorkspace; the portal did not.
    assert!(allowed(&admin, MAX, "patch", "devworkspaces", "", "dev-ws-max").await);
    let after = Api::<DevWorkspace>::namespaced(admin.clone(), "dev-ws-max")
        .list(&ListParams::default())
        .await
        .unwrap();
    assert_eq!(versions(&after.items), versions(&before.items));

    // §6.P.7: `kubectl auth can-i get pods/log -A` as the portal → no, even
    // where the user may.
    assert!(allowed(&admin, MAX, "get", "pods", "log", "dev-ws-max").await);
    for ns in ["", "dev-ws-max", "dev-ws-mobile-test", "portal"] {
        assert!(
            !allowed(&admin, PORTAL, "get", "pods", "log", ns).await,
            "{ns}"
        );
        assert!(
            !allowed(&admin, PORTAL, "list", "devworkspaces", "", ns).await,
            "{ns}"
        );
    }
}
