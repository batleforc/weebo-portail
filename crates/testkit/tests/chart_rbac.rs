//! The rendered chart's RBAC and admission policy, applied to a real
//! apiserver (envtest), checked identity by identity.
//! - §6.P.9 / T4: the portal's account holds no right at all.
//! - V1: `labsso:weebo_user` reads catalog-public and its index, nothing
//!   else; a user outside the group reads nothing.
//! - V2 / T6: `catalog-operator-grants` refuses the operator any Role or
//!   binding beyond catalog reads, even where RBAC would allow it.
//! - RFC 0009 T9 / §6.P.10: in a workspace namespace the operator may not
//!   get pods nor secrets, nor create or delete a RoleBinding; it writes its
//!   own kind only, and `catalog-operator-workspace-usage` bounds that to
//!   the object `usage` of a labelled workspace namespace.
//! - RFC 0010 §7.2 / T8, T13: the readers group reads `SelfServiceOffer`s
//!   and never writes them nor their status; the operator writes them, lists
//!   the AppProjects of `argocd` only and gets the offers' CRDs by name.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::expect_used,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use k8s_openapi::api::authorization::v1::{
    ResourceAttributes, SelfSubjectRulesReview, SelfSubjectRulesReviewSpec, SubjectAccessReview,
    SubjectAccessReviewSpec,
};
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::api::rbac::v1::{PolicyRule, Role, RoleBinding, RoleRef, Subject};
use kube::api::{ObjectMeta, PostParams};
use kube::{Api, Client};
use testkit::chart::{apply_rbac, render, render_with};
use testkit::envtest::EnvTestCluster;

const PORTAL: &str = "system:serviceaccount:portal:portal";
const OPERATOR: &str = "system:serviceaccount:portal:catalog-operator";
const SA_GROUPS: &[&str] = &["system:serviceaccounts", "system:serviceaccounts:portal"];
const READER: &str = "labsso:dev@example.com";
const READERS: &str = "labsso:weebo_user";
const WORKSPACE_NS: &str = "dev-ws-max";

struct Ask<'a> {
    verb: &'a str,
    group: &'a str,
    resource: &'a str,
    namespace: &'a str,
    name: Option<&'a str>,
}

const fn ask<'a>(verb: &'a str, group: &'a str, resource: &'a str, namespace: &'a str) -> Ask<'a> {
    Ask {
        verb,
        group,
        resource,
        namespace,
        name: None,
    }
}

async fn allowed(admin: &Client, user: &str, groups: &[&str], a: &Ask<'_>) -> bool {
    let review = SubjectAccessReview {
        spec: SubjectAccessReviewSpec {
            user: Some(user.into()),
            groups: Some(groups.iter().map(|g| (*g).into()).collect()),
            resource_attributes: Some(ResourceAttributes {
                verb: Some(a.verb.into()),
                group: Some(a.group.into()),
                resource: Some(a.resource.split('/').next().unwrap_or_default().into()),
                subresource: a.resource.split_once('/').map(|(_, s)| s.into()),
                namespace: Some(a.namespace.into()),
                name: a.name.map(Into::into),
                ..ResourceAttributes::default()
            }),
            ..SubjectAccessReviewSpec::default()
        },
        ..SubjectAccessReview::default()
    };
    let out = Api::<SubjectAccessReview>::all(admin.clone())
        .create(&PostParams::default(), &review)
        .await
        .unwrap();
    out.status.unwrap().allowed
}

async fn cluster_with_chart() -> EnvTestCluster {
    let cluster = EnvTestCluster::start().await;
    let ns: Api<Namespace> = Api::all(cluster.client());
    for name in [
        "portal",
        "catalog-public",
        "catalog-unclaimed",
        "catalog-platform",
        "team-weebo",
        WORKSPACE_NS,
    ] {
        let n = Namespace {
            metadata: ObjectMeta {
                name: Some(name.into()),
                labels: (name == WORKSPACE_NS).then(|| {
                    [(
                        "hardening.weebo.io/workspace-namespace".to_owned(),
                        "true".to_owned(),
                    )]
                    .into()
                }),
                ..Default::default()
            },
            ..Default::default()
        };
        ns.create(&PostParams::default(), &n).await.unwrap();
    }
    apply_rbac(&cluster.client(), &render(&[]).unwrap())
        .await
        .unwrap();
    cluster
}

/// §6.P.9: `kubectl auth can-i --as=system:serviceaccount:portal:portal
/// --list` shows no right on the catalog nor anywhere else.
async fn the_portal_account_holds_no_right(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    for (verb, group, resource, ns) in [
        ("list", "catalog.weebo.io", "resources", "catalog-public"),
        ("list", "catalog.weebo.io", "components", "team-weebo"),
        ("get", "", "configmaps", "catalog-public"),
        ("get", "", "secrets", "portal"),
        ("create", "", "pods", "portal"),
        ("impersonate", "", "users", ""),
    ] {
        assert!(
            !allowed(&admin, PORTAL, SA_GROUPS, &ask(verb, group, resource, ns)).await,
            "{verb} {resource}"
        );
    }
    let as_portal = cluster.client_as_user(PORTAL, SA_GROUPS).await.unwrap();
    for ns in [
        "portal",
        "catalog-public",
        "catalog-unclaimed",
        "team-weebo",
    ] {
        let review = SelfSubjectRulesReview {
            spec: SelfSubjectRulesReviewSpec {
                namespace: Some(ns.into()),
            },
            ..Default::default()
        };
        let rules = Api::<SelfSubjectRulesReview>::all(as_portal.clone())
            .create(&PostParams::default(), &review)
            .await
            .unwrap()
            .status
            .unwrap()
            .resource_rules;
        // Only the apiserver's defaults for any authenticated identity
        // (self reviews) are left.
        for rule in rules {
            let groups = rule.api_groups.unwrap_or_default();
            let resources = rule.resources.clone().unwrap_or_default();
            let read_only = rule
                .verbs
                .iter()
                .all(|v| ["get", "list", "watch"].contains(&v.as_str()));
            assert!(
                groups.iter().all(|g| g == "authorization.k8s.io" || g == "authentication.k8s.io")
                    // system:authenticated reads ClusterTrustBundles (1.33+).
                    || (groups == ["certificates.k8s.io"] && resources == ["clustertrustbundles"] && read_only),
                "{ns}: unexpected right {groups:?} {:?} {:?}",
                rule.resources,
                rule.verbs
            );
        }
    }
}

/// V1: the readers group reads the public catalog and its index, by name,
/// and nothing of catalog-unclaimed; outside the group, nothing.
async fn the_public_readers_group_reads_catalog_public_only(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    let reader = &[READERS][..];
    let index = Ask {
        name: Some("catalog-index"),
        ..ask("get", "", "configmaps", "catalog-public")
    };
    let other_cm = Ask {
        name: Some("other"),
        ..ask("get", "", "configmaps", "catalog-public")
    };
    assert!(
        allowed(
            &admin,
            READER,
            reader,
            &ask("list", "catalog.weebo.io", "resources", "catalog-public")
        )
        .await
    );
    assert!(allowed(&admin, READER, reader, &index).await);
    assert!(!allowed(&admin, READER, reader, &other_cm).await);
    assert!(
        !allowed(
            &admin,
            READER,
            reader,
            &ask("list", "catalog.weebo.io", "resources", "catalog-unclaimed")
        )
        .await
    );
    assert!(
        !allowed(
            &admin,
            READER,
            reader,
            &ask("update", "catalog.weebo.io", "resources", "catalog-public")
        )
        .await
    );
    // RFC 0008 §6.2: the global bricks' Builds are their owner's,
    // weebo_moderator; a mere reader gets the public copies only.
    let builds = |ns| ask("list", "catalog.weebo.io", "catalogbuilds", ns);
    assert!(allowed(&admin, READER, reader, &builds("catalog-public")).await);
    assert!(!allowed(&admin, READER, reader, &builds("catalog-platform")).await);
    assert!(!allowed(&admin, READER, reader, &builds("team-weebo")).await);
    assert!(
        allowed(
            &admin,
            "labsso:admin@weebo.internal",
            &["labsso:weebo_moderator"],
            &builds("catalog-platform")
        )
        .await
    );
    // A ServiceAccount is not in the group (decision V1). (The operator's
    // own account reads the catalog everywhere since phase 2: a
    // ServiceAccount without a right of its own is asked here.)
    assert!(
        !allowed(
            &admin,
            "system:serviceaccount:portal:default",
            SA_GROUPS,
            &ask("list", "catalog.weebo.io", "components", "catalog-public")
        )
        .await
    );
    assert!(
        !allowed(
            &admin,
            "labsso:x@example.com",
            &["labsso:other"],
            &ask("list", "catalog.weebo.io", "resources", "catalog-public")
        )
        .await
    );
}

/// The operator's account: what phase 1 needs, and no Secret
/// (clusterSecrets: false), no workload, no Argo CD write.
async fn the_operator_account_is_bounded(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    let index_patch = Ask {
        name: Some("catalog-index"),
        ..ask("patch", "", "configmaps", "catalog-public")
    };
    assert!(allowed(&admin, OPERATOR, SA_GROUPS, &index_patch).await);
    assert!(
        allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &ask(
                "create",
                "catalog.weebo.io",
                "resources",
                "catalog-unclaimed"
            )
        )
        .await
    );
    assert!(
        allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &ask("list", "argoproj.io", "applications", "argocd")
        )
        .await
    );
    for ns in ["catalog-public", "catalog-platform"] {
        assert!(
            allowed(
                &admin,
                OPERATOR,
                SA_GROUPS,
                &ask("create", "catalog.weebo.io", "catalogbuilds", ns)
            )
            .await,
            "{ns}"
        );
    }
    for (verb, group, resource, ns) in [
        ("get", "", "secrets", "portal"),
        ("list", "", "secrets", "argocd"),
        ("create", "", "pods", "portal"),
        ("patch", "argoproj.io", "applications", "argocd"),
        ("create", "", "configmaps", "catalog-public"),
        (
            "create",
            "rbac.authorization.k8s.io",
            "rolebindings",
            "catalog-public",
        ),
        ("create", "catalog.weebo.io", "resources", "team-weebo"),
        // Phase 2: the status of a team's Component, never its spec, and no
        // RBAC in a team namespace until weebo-si binds catalog-operator-rbac.
        ("update", "catalog.weebo.io", "components", "team-weebo"),
        ("delete", "catalog.weebo.io", "components", "team-weebo"),
        // RFC 0008 §6.2: a Build is written only where the team namespace
        // binds catalog-operator-rbac, or in the catalog namespaces.
        ("create", "catalog.weebo.io", "catalogbuilds", "team-weebo"),
        ("create", "catalog.weebo.io", "catalogbuilds", "portal"),
        (
            "create",
            "rbac.authorization.k8s.io",
            "rolebindings",
            "team-weebo",
        ),
    ] {
        assert!(
            !allowed(&admin, OPERATOR, SA_GROUPS, &ask(verb, group, resource, ns)).await,
            "{verb} {resource} in {ns}"
        );
    }
}

fn rule(groups: &[&str], resources: &[&str], verbs: &[&str]) -> PolicyRule {
    PolicyRule {
        api_groups: Some(groups.iter().map(|s| (*s).into()).collect()),
        resources: Some(resources.iter().map(|s| (*s).into()).collect()),
        verbs: verbs.iter().map(|s| (*s).into()).collect(),
        ..PolicyRule::default()
    }
}

fn role(name: &str, rules: Vec<PolicyRule>) -> Role {
    Role {
        metadata: ObjectMeta {
            name: Some(name.into()),
            ..Default::default()
        },
        rules: Some(rules),
    }
}

fn binding(name: &str, kind: &str, role: &str) -> RoleBinding {
    RoleBinding {
        metadata: ObjectMeta {
            name: Some(name.into()),
            ..Default::default()
        },
        role_ref: RoleRef {
            api_group: Some("rbac.authorization.k8s.io".into()),
            kind: kind.into(),
            name: role.into(),
        },
        subjects: Some(vec![Subject {
            kind: "User".into(),
            name: READER.into(),
            api_group: Some("rbac.authorization.k8s.io".into()),
            ..Default::default()
        }]),
    }
}

fn refused_by_policy(err: kube::Error) {
    match err {
        kube::Error::Api(s) => {
            // 422 Invalid is how the apiserver reports a policy denial.
            assert!(s.code == 422 || s.code == 403, "{s:?}");
            assert!(
                s.message.contains("catalog-operator-grants"),
                "refused, but not by the policy: {s:?}"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// T6 / §6.P.10 (envtest half): RBAC is opened wide for the operator in a
/// team namespace (roles, rolebindings, bind, escalate), and the policy
/// alone still refuses a Role that writes the catalog and a binding to
/// cluster-admin, while catalog reads pass.
async fn catalog_operator_grants_refuses_anything_but_catalog_reads(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    let ns = "team-weebo";
    let roles: Api<Role> = Api::namespaced(admin.clone(), ns);
    let wide = rule(
        &["rbac.authorization.k8s.io"],
        &["roles", "rolebindings"],
        &["*"],
    );
    let mut wide_bind = rule(
        &["rbac.authorization.k8s.io"],
        &["roles", "clusterroles"],
        &["bind", "escalate"],
    );
    wide_bind.verbs.push("get".into());
    roles
        .create(
            &PostParams::default(),
            &role("test-rbac-writer", vec![wide, wide_bind]),
        )
        .await
        .unwrap();
    let mut grant = binding("test-rbac-writer", "Role", "test-rbac-writer");
    grant.subjects = Some(vec![Subject {
        kind: "ServiceAccount".into(),
        name: "catalog-operator".into(),
        namespace: Some("portal".into()),
        ..Default::default()
    }]);
    Api::<RoleBinding>::namespaced(admin.clone(), ns)
        .create(&PostParams::default(), &grant)
        .await
        .unwrap();

    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let op_roles: Api<Role> = Api::namespaced(operator.clone(), ns);
    let op_bindings: Api<RoleBinding> = Api::namespaced(operator, ns);
    let writes = role(
        "catalog-share-evil",
        vec![rule(
            &["catalog.weebo.io"],
            &["components"],
            &["get", "update"],
        )],
    );

    // The policy is loaded asynchronously by the apiserver: wait for its
    // first refusal (10 s at most), then check every case.
    let mut first = None;
    for _ in 0..50 {
        match op_roles.create(&PostParams::default(), &writes).await {
            Err(e) => {
                first = Some(e);
                break;
            }
            Ok(_) => {
                roles
                    .delete("catalog-share-evil", &Default::default())
                    .await
                    .unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
    refused_by_policy(first.expect("the policy never refused a catalog write Role"));

    let secrets = role(
        "catalog-share-secrets",
        vec![rule(&[""], &["secrets"], &["get"])],
    );
    refused_by_policy(
        op_roles
            .create(&PostParams::default(), &secrets)
            .await
            .unwrap_err(),
    );
    refused_by_policy(
        op_bindings
            .create(
                &PostParams::default(),
                &binding("to-admin", "ClusterRole", "cluster-admin"),
            )
            .await
            .unwrap_err(),
    );
    refused_by_policy(
        op_bindings
            .create(
                &PostParams::default(),
                &binding("to-writer", "Role", "test-rbac-writer"),
            )
            .await
            .unwrap_err(),
    );

    // T2 (RFC 0008): the Build roles stay reads. A tab Role that writes
    // the Builds, or mixes them with another kind, is refused.
    for (name, resources, verbs) in [
        (
            "catalog-tab-build-evil",
            &["catalogbuilds"][..],
            &["get", "patch"][..],
        ),
        (
            "catalog-tab-build-mixed",
            &["catalogbuilds", "secrets"][..],
            &["get"][..],
        ),
        // Phase 5: the same for the Exploitation tab.
        (
            "catalog-tab-operations-evil",
            &["catalogoperations"][..],
            &["get", "delete"][..],
        ),
        (
            "catalog-tab-operations-mixed",
            &["catalogoperations", "catalogbuilds"][..],
            &["get"][..],
        ),
        // RFC 0020 §6.4: and for the plugins' tabs.
        (
            "catalog-tab-p.t-evil",
            &["catalogpanels"][..],
            &["get", "update"][..],
        ),
        (
            "catalog-tab-p.t-mixed",
            &["catalogpanels", "secrets"][..],
            &["get"][..],
        ),
    ] {
        refused_by_policy(
            op_roles
                .create(
                    &PostParams::default(),
                    &role(name, vec![rule(&["catalog.weebo.io"], resources, verbs)]),
                )
                .await
                .unwrap_err(),
        );
    }
    refused_by_policy(
        op_bindings
            .create(
                &PostParams::default(),
                &binding("catalog-tab-build-x", "ClusterRole", "admin"),
            )
            .await
            .unwrap_err(),
    );
    refused_by_policy(
        op_bindings
            .create(
                &PostParams::default(),
                &binding("catalog-tab-operations-x", "ClusterRole", "admin"),
            )
            .await
            .unwrap_err(),
    );
    let tab = role(
        "catalog-tab-build-ok",
        vec![rule(&["catalog.weebo.io"], &["catalogbuilds"], &["get"])],
    );
    op_roles.create(&PostParams::default(), &tab).await.unwrap();
    op_bindings
        .create(
            &PostParams::default(),
            &binding("catalog-tab-build-ok", "Role", "catalog-tab-build-ok"),
        )
        .await
        .unwrap();
    op_bindings
        .create(
            &PostParams::default(),
            &binding(
                "catalog-team-build-readers",
                "ClusterRole",
                "catalog-build-reader",
            ),
        )
        .await
        .unwrap();

    let panel = role(
        "catalog-tab-p.t-ok",
        vec![rule(&["catalog.weebo.io"], &["catalogpanels"], &["get"])],
    );
    op_roles
        .create(&PostParams::default(), &panel)
        .await
        .unwrap();
    op_bindings
        .create(
            &PostParams::default(),
            &binding("catalog-tab-p.t-ok", "Role", "catalog-tab-p.t-ok"),
        )
        .await
        .unwrap();
    op_bindings
        .create(
            &PostParams::default(),
            &binding(
                "catalog-team-panel-readers",
                "ClusterRole",
                "catalog-panel-reader",
            ),
        )
        .await
        .unwrap();

    // Positive controls: catalog reads, named, are admitted.
    let reads = role(
        "catalog-share-ok",
        vec![rule(&["catalog.weebo.io"], &["components"], &["get"])],
    );
    op_roles
        .create(&PostParams::default(), &reads)
        .await
        .unwrap();
    op_bindings
        .create(
            &PostParams::default(),
            &binding("catalog-share-ok", "Role", "catalog-share-ok"),
        )
        .await
        .unwrap();
    op_bindings
        .create(
            &PostParams::default(),
            &binding("catalog-reader", "ClusterRole", "catalog-reader"),
        )
        .await
        .unwrap();

    // catalog-operator-grants-delete: RBAC lets the operator delete any
    // Role here; the policy keeps it to the ones it wrote. A team's own
    // Role stays (the policy loads asynchronously: 10 s at most).
    let own = role("team-own", vec![rule(&[""], &["configmaps"], &["get"])]);
    let mut first = None;
    for _ in 0..50 {
        match roles.create(&PostParams::default(), &own).await {
            Ok(_) => {}
            Err(kube::Error::Api(s)) if s.code == 409 => {}
            Err(e) => panic!("{e:?}"),
        }
        match op_roles.delete("team-own", &Default::default()).await {
            Err(e) => {
                first = Some(e);
                break;
            }
            Ok(_) => tokio::time::sleep(std::time::Duration::from_millis(200)).await,
        }
    }
    refused_by(
        first.expect("the policy never refused deleting a team's Role"),
        "catalog-operator-grants-delete",
    );
    // Its own, labelled as it writes them, goes.
    let mut managed = role(
        "catalog-share-mine",
        vec![rule(&["catalog.weebo.io"], &["components"], &["get"])],
    );
    managed.metadata.labels = Some(
        [(
            "app.kubernetes.io/managed-by".to_owned(),
            "catalog-operator".to_owned(),
        )]
        .into(),
    );
    op_roles
        .create(&PostParams::default(), &managed)
        .await
        .unwrap();
    op_roles
        .delete("catalog-share-mine", &Default::default())
        .await
        .unwrap();
}

/// RFC 0009 §6.P.10 and T9 (rights): `kubectl auth can-i` as the operator
/// in a workspace namespace. Its own kind yes; pods, secrets, RBAC, any
/// other write no; and no RBAC write cluster-wide (only team namespaces
/// bind catalog-operator-rbac).
async fn the_operator_writes_only_its_kind_in_workspace_namespaces(cluster: &EnvTestCluster) {
    let admin = cluster.client();
    for verb in ["create", "patch", "delete"] {
        assert!(
            allowed(
                &admin,
                OPERATOR,
                SA_GROUPS,
                &ask(verb, "catalog.weebo.io", "workspaceusages", WORKSPACE_NS)
            )
            .await,
            "{verb} workspaceusages"
        );
    }
    let rbac = "rbac.authorization.k8s.io";
    for (verb, group, resource) in [
        ("get", "", "pods"),
        ("list", "", "pods"),
        ("get", "", "secrets"),
        ("create", rbac, "rolebindings"),
        ("delete", rbac, "rolebindings"),
        ("patch", rbac, "rolebindings"),
        ("create", rbac, "roles"),
        ("create", "", "configmaps"),
        ("create", "", "pods"),
        ("patch", "workspace.devfile.io", "devworkspaces"),
        ("create", "catalog.weebo.io", "components"),
        ("create", "catalog.weebo.io", "catalogbuilds"),
        ("update", "", "resourcequotas"),
        ("update", "", "namespaces"),
    ] {
        assert!(
            !allowed(
                &admin,
                OPERATOR,
                SA_GROUPS,
                &ask(verb, group, resource, WORKSPACE_NS)
            )
            .await,
            "{verb} {resource} in {WORKSPACE_NS}"
        );
    }
    for (verb, resource) in [("create", "rolebindings"), ("delete", "roles")] {
        assert!(
            !allowed(&admin, OPERATOR, SA_GROUPS, &ask(verb, rbac, resource, "")).await,
            "{verb} {resource} cluster-wide"
        );
    }
    // Feature off by default: no Longhorn nor quota read.
    assert!(
        !allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &ask("list", "longhorn.io", "volumes", "longhorn")
        )
        .await
    );
    // Nobody reads a WorkspaceUsage until weebo-si binds the reader.
    assert!(
        !allowed(
            &admin,
            "labsso:max@weebo.internal",
            &[READERS],
            &ask("get", "catalog.weebo.io", "workspaceusages", WORKSPACE_NS)
        )
        .await
    );
}

fn usage(name: &str) -> kube::api::DynamicObject {
    serde_json::from_value(serde_json::json!({
        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "WorkspaceUsage",
        "metadata": { "name": name }, "spec": {}
    }))
    .unwrap()
}

fn refused_by(err: kube::Error, policy: &str) {
    match err {
        kube::Error::Api(s) => {
            assert!(s.code == 422 || s.code == 403, "{s:?}");
            assert!(
                s.message.contains(policy),
                "refused, but not by {policy}: {s:?}"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// T9 (admission): RBAC lets the operator write `workspaceusages` in any
/// namespace; the policy alone keeps it to `usage` in a labelled workspace
/// namespace. A team namespace, or another name, is refused.
async fn catalog_operator_workspace_usage_refuses_other_names_and_namespaces(
    cluster: &EnvTestCluster,
) {
    use kube::api::{ApiResource, DynamicObject, GroupVersionKind};
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "catalog.weebo.io",
        "v1alpha1",
        "WorkspaceUsage",
    ));
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let in_ws: Api<DynamicObject> = Api::namespaced_with(operator.clone(), WORKSPACE_NS, &ar);
    let in_team: Api<DynamicObject> = Api::namespaced_with(operator, "team-weebo", &ar);
    // The policy loads asynchronously: wait for its first refusal.
    let mut first = None;
    for _ in 0..50 {
        match in_ws.create(&PostParams::default(), &usage("other")).await {
            Err(e) => {
                first = Some(e);
                break;
            }
            Ok(_) => {
                Api::<DynamicObject>::namespaced_with(cluster.client(), WORKSPACE_NS, &ar)
                    .delete("other", &Default::default())
                    .await
                    .unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
    let policy = "catalog-operator-workspace-usage";
    refused_by(first.expect("the policy never refused"), policy);
    refused_by(
        in_team
            .create(&PostParams::default(), &usage("usage"))
            .await
            .unwrap_err(),
        policy,
    );
    // The one admitted write, then its deletion.
    in_ws
        .create(&PostParams::default(), &usage("usage"))
        .await
        .unwrap();
    in_ws.delete("usage", &Default::default()).await.unwrap();
}

/// One apiserver for every check (an envtest start costs seconds).
#[tokio::test]
async fn the_chart_rbac_holds_on_a_real_apiserver() {
    let cluster = cluster_with_chart().await;
    the_portal_account_holds_no_right(&cluster).await;
    the_public_readers_group_reads_catalog_public_only(&cluster).await;
    the_operator_account_is_bounded(&cluster).await;
    catalog_operator_grants_refuses_anything_but_catalog_reads(&cluster).await;
    the_operator_writes_only_its_kind_in_workspace_namespaces(&cluster).await;
    catalog_operator_workspace_usage_refuses_other_names_and_namespaces(&cluster).await;
}

/// RFC 0010 §7.2 with self-service on (the chart's test values): reading an
/// offer is every signed-in user's, writing it or its status the
/// operator's alone (T13); the operator lists AppProjects in `argocd` only
/// and gets the offers' CRDs by name only; the portal still has nothing.
#[tokio::test]
async fn the_self_service_rights_hold_on_a_real_apiserver() {
    let cluster = EnvTestCluster::start().await;
    let ns: Api<Namespace> = Api::all(cluster.client());
    for name in [
        "portal",
        "catalog-public",
        "catalog-unclaimed",
        "catalog-platform",
        "argocd",
        "team-weebo",
    ] {
        let n = Namespace {
            metadata: ObjectMeta {
                name: Some(name.into()),
                ..Default::default()
            },
            ..Default::default()
        };
        ns.create(&PostParams::default(), &n).await.unwrap();
    }
    let admin = cluster.client();
    apply_rbac(
        &admin,
        &render_with(&["tests/values-forges.yaml"], &[]).unwrap(),
    )
    .await
    .unwrap();
    let g = "catalog.weebo.io";
    let reader = &[READERS][..];
    for verb in ["get", "list"] {
        assert!(
            allowed(
                &admin,
                READER,
                reader,
                &ask(verb, g, "selfserviceoffers", "")
            )
            .await,
            "{verb}"
        );
    }
    for (verb, resource) in [
        ("create", "selfserviceoffers"),
        ("update", "selfserviceoffers"),
        ("patch", "selfserviceoffers"),
        ("delete", "selfserviceoffers"),
        ("patch", "selfserviceoffers/status"),
        ("update", "selfserviceoffers/status"),
    ] {
        assert!(
            !allowed(&admin, READER, reader, &ask(verb, g, resource, "")).await,
            "reader {verb} {resource}"
        );
    }
    assert!(
        !allowed(&admin, READER, &[], &ask("get", g, "selfserviceoffers", "")).await,
        "outside the group"
    );
    assert!(
        !allowed(
            &admin,
            PORTAL,
            SA_GROUPS,
            &ask("get", g, "selfserviceoffers", "")
        )
        .await
    );
    for (verb, resource) in [
        ("create", "selfserviceoffers"),
        ("patch", "selfserviceoffers/status"),
        ("delete", "selfserviceoffers"),
    ] {
        assert!(
            allowed(&admin, OPERATOR, SA_GROUPS, &ask(verb, g, resource, "")).await,
            "operator {verb} {resource}"
        );
    }
    let projects = |ns| ask("list", "argoproj.io", "appprojects", ns);
    assert!(allowed(&admin, OPERATOR, SA_GROUPS, &projects("argocd")).await);
    assert!(!allowed(&admin, OPERATOR, SA_GROUPS, &projects("team-weebo")).await);
    assert!(
        !allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &ask("delete", "argoproj.io", "appprojects", "argocd")
        )
        .await
    );
    let crd = |name| Ask {
        name: Some(name),
        ..ask(
            "get",
            "apiextensions.k8s.io",
            "customresourcedefinitions",
            "",
        )
    };
    assert!(
        allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &crd("components.catalog.weebo.io")
        )
        .await
    );
    // RFC 0018 §6.2: the CatalogOperations CRD, for `status.links`.
    assert!(
        allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &crd("catalogoperations.catalog.weebo.io")
        )
        .await
    );
    // RFC 0017 §4.3: the Resource CRD, for `spec.deployedFrom` (0.8.0 left
    // it out: the bricks carried no deployment).
    assert!(
        allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &crd("resources.catalog.weebo.io")
        )
        .await
    );
    assert!(!allowed(&admin, OPERATOR, SA_GROUPS, &crd("secrets.example.io")).await);
    assert!(
        !allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &ask(
                "list",
                "apiextensions.k8s.io",
                "customresourcedefinitions",
                ""
            )
        )
        .await
    );
    assert!(
        !allowed(
            &admin,
            OPERATOR,
            SA_GROUPS,
            &ask("get", "", "secrets", "argocd")
        )
        .await
    );
}
