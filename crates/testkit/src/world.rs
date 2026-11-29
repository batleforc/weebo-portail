//! The phase 2 world in envtest, as weebo-si lays it (RFC 0007 §6.4, §13):
//! the chart's RBAC and policy; two team namespaces, `team-weebo` and
//! `team-mobile`, each binding `catalog-operator-rbac` to the operator; a
//! workspace namespace; `catalog-platform` (RFC 0008 §6.7); the two teams, a user in each (plus an inactive one
//! and one without e-mail); two `ForgejoRepository` mirrors.
#![expect(
    clippy::unwrap_used,
    reason = "test harness: a panic is a failed test, at its call site"
)]

use catalog_api::{Component, ComponentSpec, LocationRef, Visibility};
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::api::rbac::v1::{ClusterRole, RoleBinding};
use kube::api::{ObjectMeta, PostParams};
use kube::{Api, Client};
use serde_json::json;

use crate::chart::{apply_rbac, render};
use crate::crds::{create, install_devworkspace, install_phase2};
use crate::envtest::EnvTestCluster;

pub const OPERATOR: &str = "system:serviceaccount:portal:catalog-operator";
pub const SA_GROUPS: &[&str] = &["system:serviceaccounts", "system:serviceaccounts:portal"];
/// A member of `weebo` and one of `mobile`, as the apiserver names them.
pub const MAX: &str = "labsso:max@weebo.internal";
pub const MOBILE: &str = "labsso:mobile-test@weebo.internal";
/// Everyone signed in through Dex is in it (chart `publicReadersGroup`).
pub const READERS: &str = "labsso:weebo_user";
pub const IMAGE: &str = "batleforc-org/WeeboDevImage";

/// The world, laid by the admin client.
pub async fn phase2(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    for (name, labels) in [
        ("portal", json!({})),
        ("catalog-public", json!({})),
        ("catalog-unclaimed", json!({})),
        ("catalog-platform", json!({})),
        ("forgejo", json!({})),
        (
            "team-weebo",
            json!({ "platform.weebo.io/team": "weebo", "weebo.io/team": "weebo" }),
        ),
        (
            "team-mobile",
            json!({ "platform.weebo.io/team": "mobile", "weebo.io/team": "mobile" }),
        ),
        (
            "dev-ws-max",
            json!({ "platform.weebo.io/team": "weebo", "weebo.io/team": "weebo",
                    "hardening.weebo.io/workspace-namespace": "true" }),
        ),
    ] {
        let ns: Namespace =
            serde_json::from_value(json!({ "metadata": { "name": name, "labels": labels } }))
                .unwrap();
        Api::<Namespace>::all(admin.clone())
            .create(&PostParams::default(), &ns)
            .await
            .unwrap();
    }
    apply_rbac(
        &admin,
        &render(&["operator.forgejoCr.enabled=true"]).unwrap(),
    )
    .await
    .unwrap();
    // What weebo-si lays with each team namespace (2.argo/helm/catalog-teams).
    for ns in ["team-weebo", "team-mobile"] {
        let rb: RoleBinding = serde_json::from_value(json!({
            "metadata": { "name": "catalog-operator-rbac" },
            "roleRef": { "apiGroup": "rbac.authorization.k8s.io", "kind": "ClusterRole", "name": "catalog-operator-rbac" },
            "subjects": [{ "kind": "ServiceAccount", "name": "catalog-operator", "namespace": "portal" }]
        }))
        .unwrap();
        Api::<RoleBinding>::namespaced(admin.clone(), ns)
            .create(&PostParams::default(), &rb)
            .await
            .unwrap();
    }
    install_phase2(&admin).await.unwrap();
    for team in ["weebo", "mobile"] {
        create(
            &admin,
            json!({ "apiVersion": "hardening.weebo.io/v1alpha1", "kind": "WeeboSiTeam",
                    "metadata": { "name": team },
                    "spec": { "namespaceSelector": { "matchLabels": { "weebo.io/team": team } } } }),
        )
        .await
        .unwrap();
    }
    for (name, email, team, active) in [
        ("batleforc", Some("max@weebo.internal"), "weebo", true),
        (
            "mobile-test",
            Some("mobile-test@weebo.internal"),
            "mobile",
            true,
        ),
        ("gone", Some("gone@weebo.internal"), "weebo", false),
        ("no-email", None, "weebo", true),
    ] {
        create(
            &admin,
            json!({ "apiVersion": "hardening.weebo.io/v1alpha1", "kind": "WeeboSiUser",
                    "metadata": { "name": name },
                    "spec": { "username": name, "email": email, "team": team, "active": active } }),
        )
        .await
        .unwrap();
    }
    for (name, repo) in [
        ("mirror-weebodevimage", "WeeboDevImage"),
        ("mirror-weebo-si", "weebo-si"),
    ] {
        create(
            &admin,
            json!({ "apiVersion": "forgejo.weebo.io/v1alpha1", "kind": "ForgejoRepository",
                    "metadata": { "name": name, "namespace": "forgejo" },
                    "spec": { "organizationRef": { "name": "batleforc-org" }, "name": repo,
                              "migrate": { "cloneAddr": format!("https://github.com/batleforc/{repo}.git"), "mirror": true } } }),
        )
        .await
        .unwrap();
    }
}

/// A `Component` committed to a team's declaration repository (Argo CD
/// applies it with admin rights).
pub async fn declare(
    admin: &Client,
    namespace: &str,
    name: &str,
    slugs: &[(&str, &str)],
    shared: &[&str],
) {
    let c = Component {
        metadata: ObjectMeta {
            name: Some(name.to_owned()),
            ..ObjectMeta::default()
        },
        spec: ComponentSpec {
            locations: slugs
                .iter()
                .map(|(forge, slug)| LocationRef {
                    forge: (*forge).to_owned(),
                    slug: (*slug).to_owned(),
                })
                .collect(),
            visibility: Visibility::Team,
            shared_with: shared.iter().map(|s| (*s).to_owned()).collect(),
            tabs: Default::default(),
        },
        status: None,
    };
    Api::<Component>::namespaced(admin.clone(), namespace)
        .create(&PostParams::default(), &c)
        .await
        .unwrap();
}

/// The RFC 0009 world, on top of [`phase2`]: the `DevWorkspace` CRD, a
/// second workspace namespace (`dev-ws-mobile-test`), and in each the
/// rights Che and weebo-si's `user-app` give its owner: a `RoleBinding` to
/// the owner's `labsso:<e-mail>` towards a role as wide as Che's (RFC 0009
/// [R1]: patch devworkspaces, delete pods, read secrets and logs). The
/// portal must do less with that token than it allows. And, as weebo-si's
/// `user-app` lays it (RFC 0009 §6.2, decision V1), a `RoleBinding` of the
/// owner to the chart's `workspace-usage-reader`.
pub async fn workspaces(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    let ns: Namespace = serde_json::from_value(json!({ "metadata": {
        "name": "dev-ws-mobile-test",
        "labels": { "platform.weebo.io/team": "mobile", "weebo.io/team": "mobile",
                    "hardening.weebo.io/workspace-namespace": "true" } } }))
    .unwrap();
    Api::<Namespace>::all(admin.clone())
        .create(&PostParams::default(), &ns)
        .await
        .unwrap();
    install_devworkspace(&admin).await.unwrap();
    let role: ClusterRole = serde_json::from_value(json!({
        "metadata": { "name": "che-cheworkspaces-devworkspace-clusterrole" },
        "rules": [
            { "apiGroups": ["workspace.devfile.io"], "resources": ["devworkspaces"],
              "verbs": ["get", "list", "watch", "create", "patch", "update", "delete"] },
            { "apiGroups": [""], "resources": ["pods", "pods/log", "events", "secrets", "persistentvolumeclaims"],
              "verbs": ["get", "list", "watch"] },
            { "apiGroups": [""], "resources": ["pods", "secrets"], "verbs": ["delete", "create"] }
        ]
    }))
    .unwrap();
    Api::<ClusterRole>::all(admin.clone())
        .create(&PostParams::default(), &role)
        .await
        .unwrap();
    for (ns, user) in [("dev-ws-max", MAX), ("dev-ws-mobile-test", MOBILE)] {
        for (name, role) in [
            (
                "che-devworkspace",
                "che-cheworkspaces-devworkspace-clusterrole",
            ),
            ("workspace-usage-reader", "workspace-usage-reader"),
        ] {
            let rb: RoleBinding = serde_json::from_value(json!({
                "metadata": { "name": name },
                "roleRef": { "apiGroup": "rbac.authorization.k8s.io", "kind": "ClusterRole",
                             "name": role },
                "subjects": [{ "apiGroup": "rbac.authorization.k8s.io", "kind": "User", "name": user }]
            }))
            .unwrap();
            Api::<RoleBinding>::namespaced(admin.clone(), ns)
                .create(&PostParams::default(), &rb)
                .await
                .unwrap();
        }
    }
}
