//! RFC 0018 end to end in envtest: the operator's pass (its account, the
//! chart's RBAC, a recorded Forgejo) copies the team's contact from its
//! namespace's annotation into each `Component`; the portal reads it with
//! each viewer's identity.
//! - T4 (refusal): a user of no team reads neither the project nor its
//!   contact.

mod common;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::Component;
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_domain::component::ForgeView;
use catalog_domain::operations::ANNOTATION_CONTACT;
use common::{TestClients, json, portal_with};
use k8s_openapi::api::core::v1::Namespace;
use kube::Api;
use kube::api::{Patch, PatchParams};
use testkit::chart::{apply_rbac, render};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const OTHER: &str = "labsso:other@weebo.internal";
const OTHER_MAIL: &str = "other@weebo.internal";
const CHAT: &str = "https://chat.weebo.poc/channel/weebo-astreinte";

#[tokio::test]
async fn a_contact_follows_the_project_rights() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    apply_rbac(
        &admin,
        &render(&["operator.forgejoCr.enabled=true"]).unwrap(),
    )
    .await
    .unwrap();
    let forge = RecordedForgejo::start().await;
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;
    Api::<Namespace>::all(admin.clone())
        .patch(
            "team-weebo",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "metadata": { "annotations": {
                ANNOTATION_CONTACT: format!(" {CHAT}\u{202E} ")
            } } })),
        )
        .await
        .unwrap();

    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let mut pass = ComponentPass::new(
        KubeComponents::new(
            operator.clone(),
            "catalog-public".into(),
            "catalog-unclaimed".into(),
        ),
        vec![ForgeEntry::new(
            ForgeView {
                id: "forgejo".into(),
                host: "git.weebo.poc".into(),
                allowed_owners: vec!["batleforc-org".into()],
            },
            client,
            jiff::SignedDuration::from_secs(900),
        )],
        None::<Mirrors<ForgejoMirrors>>,
    );
    let report = pass.run("2026-11-29T21:00:00Z".parse().unwrap()).await;
    assert!(report.errors.is_empty(), "{report:?}");

    // As kubectl reads it: cleaned (trimmed, no bidi control).
    let c = Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .get("weebodevimage")
        .await
        .unwrap();
    assert_eq!(c.status.unwrap().contact.as_deref(), Some(CHAT));

    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_other = cluster.client_as_user(OTHER, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max);
    clients.0.insert(OTHER_MAIL.into(), as_other);
    let portal = portal_with(FakeIssuer::start().await, clients, None).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let other = portal.login(OTHER_MAIL, &["weebo_user"]).await;
    let path = "/api/v1/components/team-weebo/weebodevimage";
    let card = json(portal.get(path, Some(&max)).await).await;
    assert_eq!(card["contact"], CHAT, "{card}");
    // T4: no project, no contact.
    let res = portal.get(path, Some(&other)).await;
    assert_eq!(res.status(), 404);
    let body = json(res).await.to_string();
    assert!(!body.contains("chat.weebo.poc"), "{body}");
    let list = json(portal.get("/api/v1/components", Some(&other)).await).await;
    assert!(!list.to_string().contains("chat.weebo.poc"), "{list}");
}
