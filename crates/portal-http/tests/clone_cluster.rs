//! RFC 0009 phase 4 in envtest: « Vérifier le clone » reads pods and the
//! log **with the viewer's identity** (the harness stands in for their
//! OIDC token), and the apiserver's RBAC decides. Envtest has no kubelet:
//! a log read that passes RBAC gets an empty log (the pod has no node);
//! the log's content is tested against a recording apiserver
//! (`clone_check.rs`).
//! - §6.P.3 (identity): max's check lists his workspace's pods and asks
//!   its log as max: RBAC lets it through;
//! - the log refused by the apiserver → « Vos droits ne permettent pas de
//!   lire ce log » (a user who may list pods but not read their logs);
//! - T1, T5: another user's pods and logs are refused to them by the
//!   apiserver; the portal's own account still may not read `pods/log`.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use common::{TestClients, dashboard, json, portal_with};
use k8s_openapi::api::core::v1::{Namespace, Pod, ServiceAccount};
use k8s_openapi::api::rbac::v1::{Role, RoleBinding};
use kube::api::{ListParams, LogParams, Patch, PatchParams, PostParams};
use kube::{Api, Client};
use portal_http::dashboard::DevWorkspace;
use testkit::envtest::EnvTestCluster;
use testkit::oidc::FakeIssuer;
use testkit::world::{MAX, MOBILE, READERS, phase2, workspaces};

const MAX_MAIL: &str = "max@weebo.internal";
const NOLOG: &str = "labsso:nolog@weebo.internal";
const NOLOG_MAIL: &str = "nolog@weebo.internal";

async fn create<K>(admin: &Client, ns: &str, value: serde_json::Value)
where
    K: kube::Resource<Scope = kube::core::NamespaceResourceScope>
        + Clone
        + std::fmt::Debug
        + serde::de::DeserializeOwned
        + serde::Serialize,
    K::DynamicType: Default,
{
    let object: K = serde_json::from_value(value).unwrap();
    Api::<K>::namespaced(admin.clone(), ns)
        .create(&PostParams::default(), &object)
        .await
        .unwrap();
}

/// A running workspace `name` (id `id`) and its pod, as the DevWorkspace
/// Operator lays them out (RFC 0009 [R7]).
async fn running(admin: &Client, ns: &str, name: &str, id: &str) {
    create::<DevWorkspace>(
        admin,
        ns,
        serde_json::json!({ "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspace",
                            "metadata": { "name": name }, "spec": { "started": true } }),
    )
    .await;
    Api::<DevWorkspace>::namespaced(admin.clone(), ns)
        .patch_status(
            name,
            &PatchParams::default(),
            &Patch::Merge(
                serde_json::json!({ "status": { "phase": "Running", "devworkspaceId": id } }),
            ),
        )
        .await
        .unwrap();
    // No controller-manager in envtest: the account admission looks up.
    let sa = Api::<ServiceAccount>::namespaced(admin.clone(), ns);
    if sa.get_opt("default").await.unwrap().is_none() {
        create::<ServiceAccount>(
            admin,
            ns,
            serde_json::json!({ "metadata": { "name": "default" } }),
        )
        .await;
    }
    create::<Pod>(
        admin,
        ns,
        serde_json::json!({
            "metadata": { "name": format!("{id}-6d9f-x7k2"),
                          "labels": { "controller.devfile.io/devworkspace_id": id } },
            "spec": { "automountServiceAccountToken": false,
                      "initContainers": [{ "name": "project-clone", "image": "quay.io/devfile/project-clone" }],
                      "containers": [{ "name": "tools", "image": "quay.io/devfile/universal-developer-image" }] }
        }),
    )
    .await;
}

#[tokio::test]
async fn the_clone_log_is_read_as_the_viewer_and_refused_by_the_apiserver() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    workspaces(&cluster).await;
    let admin = cluster.client();
    running(&admin, "dev-ws-max", "weebo-dotfiles-che", "workspace3c4d").await;

    // `nolog`: may list their workspaces and pods, not read the logs.
    let ns: Namespace =
        serde_json::from_value(serde_json::json!({ "metadata": { "name": "dev-ws-nolog" } }))
            .unwrap();
    Api::<Namespace>::all(admin.clone())
        .create(&PostParams::default(), &ns)
        .await
        .unwrap();
    create::<Role>(
        &admin,
        "dev-ws-nolog",
        serde_json::json!({ "metadata": { "name": "no-log" }, "rules": [
            { "apiGroups": ["workspace.devfile.io"], "resources": ["devworkspaces"], "verbs": ["get", "list"] },
            { "apiGroups": [""], "resources": ["pods"], "verbs": ["get", "list"] } ] }),
    )
    .await;
    create::<RoleBinding>(
        &admin,
        "dev-ws-nolog",
        serde_json::json!({ "metadata": { "name": "no-log" },
            "roleRef": { "apiGroup": "rbac.authorization.k8s.io", "kind": "Role", "name": "no-log" },
            "subjects": [{ "apiGroup": "rbac.authorization.k8s.io", "kind": "User", "name": NOLOG }] }),
    )
    .await;
    running(&admin, "dev-ws-nolog", "mine", "workspace7a8b").await;

    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let as_nolog = cluster.client_as_user(NOLOG, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max.clone());
    clients.0.insert(NOLOG_MAIL.into(), as_nolog);
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let nolog = portal.login(NOLOG_MAIL, &["weebo_user"]).await;

    // §6.P.3 (identity): RBAC lets max read his own log; without a node,
    // this apiserver answers an empty log, as it does to max's own client.
    let body = json(
        portal
            .get(
                "/api/v1/me/workspaces/weebo-dotfiles-che/clone-check",
                Some(&max),
            )
            .await,
    )
    .await;
    assert_eq!(body["outcome"], "read", "{body}");
    assert_eq!(body["log"], "");
    assert_eq!(body["diagnostic"], serde_json::Value::Null);
    let pods = Api::<Pod>::namespaced(as_max.clone(), "dev-ws-max");
    let pod = "workspace3c4d-6d9f-x7k2";
    let direct = pods
        .logs(
            pod,
            &LogParams {
                container: Some("project-clone".into()),
                ..LogParams::default()
            },
        )
        .await;
    assert!(
        matches!(direct, Ok(ref log) if log.is_empty()),
        "{direct:?}"
    );

    // §4.3: the log refused by the apiserver → `refused`, nothing else.
    let body = json(
        portal
            .get("/api/v1/me/workspaces/mine/clone-check", Some(&nolog))
            .await,
    )
    .await;
    assert_eq!(body["outcome"], "refused", "{body}");
    assert_eq!(body["log"], serde_json::Value::Null);

    // T1, T5: another user cannot list max's pods nor read their logs.
    let theirs = Api::<Pod>::namespaced(as_mobile, "dev-ws-max");
    let list = theirs.list(&ListParams::default()).await;
    assert!(
        matches!(list, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{list:?}"
    );
    let log = theirs.logs(pod, &LogParams::default()).await;
    assert!(
        matches!(log, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{log:?}"
    );
}
