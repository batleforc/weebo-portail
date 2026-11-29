//! The phase 2 pass against a real apiserver, **as the operator's account**
//! with the chart's RBAC and policy, and a recorded Forgejo:
//! - §6.P.2: a confirmed declaration of `team-weebo` is `Ready=True`, with
//!   its locations;
//! - §6.P.5 / T5: `mobile` declaring `weebo`'s repository gets
//!   `OwnerNotConfirmed` and an empty status; as a second location of its
//!   own project, `confirmed: false` and no status call;
//! - §6.P.6 / T8: `github:torvalds/linux` → `LocationNotAllowed`, no call;
//! - T13: a Component in a workspace namespace → `NotATeamNamespace`, and
//!   the operator cannot write a right there;
//! - T6 / §6.P.8: the rights created are exactly those of `sharedWith`,
//!   added and withdrawn with it, and each passes `catalog-operator-grants`;
//! - the undeclared mirror lands in `catalog-unclaimed`.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use std::collections::BTreeSet;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::{Component, ComponentStatus, reason};
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_domain::component::ForgeView;
use k8s_openapi::api::authorization::v1::{
    ResourceAttributes, SubjectAccessReview, SubjectAccessReviewSpec,
};
use k8s_openapi::api::rbac::v1::{Role, RoleBinding};
use kube::api::{ListParams, Patch, PatchParams, PostParams};
use kube::{Api, Client, ResourceExt};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, SA_GROUPS, declare, phase2};

type Pass = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

fn pass(operator: &Client, forge: &RecordedForgejo) -> Pass {
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let view = ForgeView {
        id: "forgejo".into(),
        host: "git.weebo.poc".into(),
        allowed_owners: vec!["batleforc-org".into(), "weebo-si-operator".into()],
    };
    ComponentPass::new(
        KubeComponents::new(
            operator.clone(),
            "catalog-public".into(),
            "catalog-unclaimed".into(),
        ),
        vec![ForgeEntry::new(
            view,
            client,
            jiff::SignedDuration::from_secs(900),
        )],
        Some(Mirrors {
            source: ForgejoMirrors::new(operator.clone()),
            forge: "forgejo".into(),
        }),
    )
}

async fn status(admin: &Client, ns: &str, name: &str) -> ComponentStatus {
    Api::<Component>::namespaced(admin.clone(), ns)
        .get(name)
        .await
        .unwrap()
        .status
        .unwrap()
}

fn ready(s: &ComponentStatus) -> (String, String) {
    let c = s.ready().unwrap();
    (c.status.clone(), c.reason.clone())
}

async fn names<K>(api: &Api<K>) -> BTreeSet<String>
where
    K: Clone + serde::de::DeserializeOwned + std::fmt::Debug + kube::Resource,
{
    api.list(&ListParams::default())
        .await
        .unwrap()
        .items
        .iter()
        .map(ResourceExt::name_any)
        .collect()
}

async fn can(
    admin: &Client,
    user: &str,
    verb: &str,
    resource: &str,
    ns: &str,
    name: Option<&str>,
) -> bool {
    let review = SubjectAccessReview {
        spec: SubjectAccessReviewSpec {
            user: Some(user.into()),
            groups: Some(if user == OPERATOR {
                SA_GROUPS.iter().map(|g| (*g).into()).collect()
            } else {
                vec!["labsso:weebo_user".into()]
            }),
            resource_attributes: Some(ResourceAttributes {
                verb: Some(verb.into()),
                group: Some(
                    if resource.starts_with("role") {
                        "rbac.authorization.k8s.io"
                    } else {
                        "catalog.weebo.io"
                    }
                    .into(),
                ),
                resource: Some(resource.into()),
                namespace: Some(ns.into()),
                name: name.map(Into::into),
                ..ResourceAttributes::default()
            }),
            ..SubjectAccessReviewSpec::default()
        },
        ..SubjectAccessReview::default()
    };
    Api::<SubjectAccessReview>::all(admin.clone())
        .create(&PostParams::default(), &review)
        .await
        .unwrap()
        .status
        .unwrap()
        .allowed
}

#[tokio::test]
async fn the_operator_confirms_refuses_and_grants_with_the_chart_rights() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    let forge = RecordedForgejo::start().await;
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;
    declare(
        &admin,
        "team-mobile",
        "app-mobile",
        &[
            ("forgejo", "weebo-si-operator/weebo-forgejo"),
            ("forgejo", IMAGE),
        ],
        &[],
    )
    .await;
    declare(&admin, "team-mobile", "stolen", &[("forgejo", IMAGE)], &[]).await;
    declare(
        &admin,
        "team-mobile",
        "linux",
        &[("github", "torvalds/linux")],
        &[],
    )
    .await;
    declare(&admin, "dev-ws-max", "sneaky", &[("forgejo", IMAGE)], &[]).await;

    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let mut pass = pass(&operator, &forge);
    let report = pass.run(jiff::Timestamp::now()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(
        report.beats.contains(&"forgejo".to_owned())
            && report.beats.contains(&"forgejo-cr".to_owned())
    );

    // §6.P.2
    let s = status(&admin, "team-weebo", "weebodevimage").await;
    assert_eq!(ready(&s), ("True".into(), reason::READY.into()));
    assert_eq!(s.team.as_deref(), Some("weebo"));
    assert_eq!(s.descriptor.as_ref().unwrap().title, "weebodevimage");
    assert_eq!(
        s.locations[0].head.as_deref(),
        Some("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678")
    );
    assert_eq!(s.locations[0].default_branch.as_deref(), Some("main"));
    assert!(s.ready().unwrap().last_transition_time.is_some());

    // §6.P.5 / T5, first location: nothing of the repository is written.
    let s = status(&admin, "team-mobile", "stolen").await;
    assert_eq!(
        ready(&s),
        ("False".into(), reason::OWNER_NOT_CONFIRMED.into())
    );
    assert_eq!(
        s.ready().unwrap().message,
        "catalog-info.yaml of forgejo:batleforc-org/WeeboDevImage names \"weebo\" as owner, not \"mobile\"."
    );
    assert!(s.descriptor.is_none() && s.locations.is_empty());
    // Second location: listed empty, warned, and its head never asked.
    let s = status(&admin, "team-mobile", "app-mobile").await;
    assert_eq!(ready(&s), ("True".into(), reason::READY.into()));
    assert!(
        !s.locations[1].confirmed
            && s.locations[1].head.is_none()
            && s.locations[1].visibility.is_none()
    );
    assert!(
        s.conditions
            .iter()
            .any(|c| c.type_ == reason::LOCATION_NOT_CONFIRMED)
    );
    let seen = forge.seen();
    let heads = seen
        .iter()
        .filter(|l| l.contains(&format!("{IMAGE}/branches")))
        .count();
    assert_eq!(
        heads, 1,
        "only weebo's confirmed read asks the head: {seen:?}"
    );

    // §6.P.6 / T8: never asked.
    let s = status(&admin, "team-mobile", "linux").await;
    assert_eq!(
        ready(&s),
        ("False".into(), reason::LOCATION_NOT_ALLOWED.into())
    );
    assert!(!seen.iter().any(|l| l.contains("torvalds")), "{seen:?}");

    // T13: a workspace namespace is not a team namespace, and holds no
    // right the operator could write.
    let s = status(&admin, "dev-ws-max", "sneaky").await;
    assert_eq!(
        ready(&s),
        ("False".into(), reason::NOT_A_TEAM_NAMESPACE.into())
    );
    assert!(
        !can(
            &admin,
            OPERATOR,
            "create",
            "rolebindings",
            "dev-ws-max",
            None
        )
        .await
    );
    assert!(
        names(&Api::<RoleBinding>::namespaced(admin.clone(), "dev-ws-max"))
            .await
            .is_empty()
    );

    // T6: exactly the team binding, for the active members with an e-mail.
    let weebo_rb: Api<RoleBinding> = Api::namespaced(admin.clone(), "team-weebo");
    let weebo_roles: Api<Role> = Api::namespaced(admin.clone(), "team-weebo");
    let readers = weebo_rb.get("catalog-team-readers").await.unwrap();
    let subjects: Vec<String> = readers
        .subjects
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(subjects, [MAX]);
    assert_eq!(readers.role_ref.name, "catalog-reader");
    assert_eq!(names(&weebo_roles).await, BTreeSet::new());
    let mobile_rb: Api<RoleBinding> = Api::namespaced(admin.clone(), "team-mobile");
    let subjects: Vec<String> = mobile_rb
        .get("catalog-team-readers")
        .await
        .unwrap()
        .subjects
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(subjects, [MOBILE]);
    assert!(can(&admin, MAX, "list", "components", "team-weebo", None).await);
    assert!(
        !can(
            &admin,
            MOBILE,
            "get",
            "components",
            "team-weebo",
            Some("weebodevimage")
        )
        .await
    );

    // The undeclared mirror is discovered, the declared one is not.
    let unclaimed: Api<Component> = Api::namespaced(admin.clone(), "catalog-unclaimed");
    assert_eq!(
        names(&unclaimed).await,
        BTreeSet::from(["forgejo.batleforc-org.weebo-si".to_owned()])
    );

    // §6.P.8: `sharedWith: [mobile]` by a commit → a named right for mobile.
    let comps: Api<Component> = Api::namespaced(admin.clone(), "team-weebo");
    comps
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": { "sharedWith": ["mobile", "ghost"] } })),
        )
        .await
        .unwrap();
    let report = pass.run(jiff::Timestamp::now()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(
        names(&weebo_roles).await,
        BTreeSet::from(["catalog-share-weebodevimage".to_owned()])
    );
    let share = weebo_rb.get("catalog-share-weebodevimage").await.unwrap();
    assert_eq!(
        share
            .subjects
            .unwrap()
            .into_iter()
            .map(|s| s.name)
            .collect::<Vec<_>>(),
        [MOBILE]
    );
    assert_eq!(
        share.metadata.owner_references.unwrap()[0].name,
        "weebodevimage"
    );
    assert!(
        can(
            &admin,
            MOBILE,
            "get",
            "components",
            "team-weebo",
            Some("weebodevimage")
        )
        .await
    );
    assert!(
        !can(
            &admin,
            MOBILE,
            "get",
            "components",
            "team-weebo",
            Some("other")
        )
        .await
    );
    assert!(!can(&admin, MOBILE, "list", "components", "team-weebo", None).await);
    assert!(
        !can(
            &admin,
            MOBILE,
            "update",
            "components",
            "team-weebo",
            Some("weebodevimage")
        )
        .await
    );
    let s = status(&admin, "team-weebo", "weebodevimage").await;
    assert!(s.conditions.iter().any(|c| c.type_ == reason::UNKNOWN_TEAM));

    // The reverse commit → the right goes.
    comps
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": { "sharedWith": null } })),
        )
        .await
        .unwrap();
    pass.run(jiff::Timestamp::now()).await;
    assert!(names(&weebo_roles).await.is_empty());
    assert_eq!(
        names(&weebo_rb).await,
        BTreeSet::from([
            "catalog-operator-rbac".to_owned(),
            "catalog-team-readers".to_owned()
        ])
    );
    assert!(
        !can(
            &admin,
            MOBILE,
            "get",
            "components",
            "team-weebo",
            Some("weebodevimage")
        )
        .await
    );
}
