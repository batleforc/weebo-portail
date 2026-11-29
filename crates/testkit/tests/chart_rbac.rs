//! The rendered chart's RBAC and admission policy, applied to a real
//! apiserver (envtest), checked identity by identity.
//! - §6.P.9 / T4: the portal's account holds no right at all.
//! - V1: `labsso:weebo_user` reads catalog-public and its index, nothing
//!   else; a user outside the group reads nothing.
//! - V2 / T6: `catalog-operator-grants` refuses the operator any Role or
//!   binding beyond catalog reads, even where RBAC would allow it.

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
use testkit::chart::{apply_rbac, render};
use testkit::envtest::EnvTestCluster;

const PORTAL: &str = "system:serviceaccount:portal:portal";
const OPERATOR: &str = "system:serviceaccount:portal:catalog-operator";
const SA_GROUPS: &[&str] = &["system:serviceaccounts", "system:serviceaccounts:portal"];
const READER: &str = "labsso:dev@example.com";
const READERS: &str = "labsso:weebo_user";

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
                resource: Some(a.resource.into()),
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
}

/// One apiserver for every check (an envtest start costs seconds).
#[tokio::test]
async fn the_chart_rbac_holds_on_a_real_apiserver() {
    let cluster = cluster_with_chart().await;
    the_portal_account_holds_no_right(&cluster).await;
    the_public_readers_group_reads_catalog_public_only(&cluster).await;
    the_operator_account_is_bounded(&cluster).await;
    catalog_operator_grants_refuses_anything_but_catalog_reads(&cluster).await;
}
