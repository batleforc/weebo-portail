//! The projects, end to end in envtest: the operator's pass (its account,
//! a recorded Forgejo) writes statuses and rights; the portal reads them
//! **with each viewer's identity** (two users, two teams).
//! - §6.P.2: the confirmed project of `weebo` is on its member's page,
//!   with its locations;
//! - §6.P.3: the portal shows exactly what the user's own client lists in
//!   `team-weebo` and `catalog-public`; `list -A` is `Forbidden`;
//! - §6.P.7 / T1: a member of `mobile` asking for `weebo`'s project gets
//!   `404`, the apiserver having refused **their** identity;
//! - §6.P.8: `sharedWith: [mobile]` → `200` and "shared with you"; the
//!   reverse commit → `404` again;
//! - a project `Ready=False` stays on its team's page with its reason, and
//!   its card shows the reason and message only.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::collections::BTreeMap;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::{CatalogIndex, Component, INDEX_NAME};
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_domain::component::ForgeView;
use common::{TestClients, json, portal};
use k8s_openapi::api::core::v1::ConfigMap;
use kube::api::{ListParams, ObjectMeta, Patch, PatchParams};
use kube::{Api, Client, ResourceExt};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";

type Pass = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

fn operator_pass(operator: &Client, forge: &RecordedForgejo) -> Pass {
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let view = ForgeView {
        id: "forgejo".into(),
        host: "git.weebo.poc".into(),
        allowed_owners: vec!["batleforc-org".into()],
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
        None::<Mirrors<ForgejoMirrors>>,
    )
}

async fn write_index(admin: &Client) {
    let data = CatalogIndex {
        team_namespaces: vec!["team-mobile".into(), "team-weebo".into()],
        heartbeat: BTreeMap::from([("forgejo".to_owned(), jiff::Timestamp::now())]),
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

fn listed(page: &serde_json::Value) -> Vec<String> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{}/{}",
                p["namespace"].as_str().unwrap(),
                p["name"].as_str().unwrap()
            )
        })
        .collect()
}

async fn share(admin: &Client, with: serde_json::Value) {
    Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": { "sharedWith": with } })),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn each_viewer_sees_what_the_apiserver_grants_them() {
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
    declare(&admin, "team-mobile", "stolen", &[("forgejo", IMAGE)], &[]).await;
    write_index(&admin).await;
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let mut pass = operator_pass(&operator, &forge);
    let report = pass.run(jiff::Timestamp::now()).await;
    assert!(report.errors.is_empty(), "{report:?}");

    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max.clone());
    clients.0.insert(MOBILE_MAIL.into(), as_mobile.clone());
    let portal = portal(FakeIssuer::start().await, clients).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;

    // §6.P.2 and §6.P.3.
    let res = portal.get("/api/v1/components", Some(&max)).await;
    assert_eq!(res.status(), 200);
    let page = json(res).await;
    assert_eq!(listed(&page), ["team-weebo/weebodevimage"]);
    assert_eq!(page["items"][0]["ready"], true);
    assert_eq!(page["items"][0]["shared"], false);
    assert_eq!(page["items"][0]["forges"], serde_json::json!(["forgejo"]));
    // RFC 0013 §4.4: what a row shows, from the same object.
    let row = &page["items"][0];
    assert!(row["head"].is_string(), "{row}");
    assert!(row["checks"].is_array() && row["type"].is_string(), "{row}");
    assert!(
        row["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| !["ci", "lint"].contains(&c["name"].as_str().unwrap())),
        "T2: never a Build check in the list: {row}"
    );
    assert_eq!(page["catalog"]["stale"], false);
    let mut own: Vec<String> = Vec::new();
    for ns in ["team-weebo", "catalog-public"] {
        let list = Api::<Component>::namespaced(as_max.clone(), ns)
            .list(&ListParams::default())
            .await
            .unwrap();
        own.extend(list.items.iter().map(|c| format!("{ns}/{}", c.name_any())));
    }
    assert_eq!(listed(&page), own, "the portal shows what kubectl lists");
    let all = Api::<Component>::all(as_max.clone())
        .list(&ListParams::default())
        .await;
    assert!(
        matches!(all, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{all:?}"
    );
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&max))
            .await,
    )
    .await;
    assert_eq!(card["title"], "weebodevimage");
    assert_eq!(card["locations"][0]["slug"], IMAGE);
    assert_eq!(
        card["locations"][0]["head"],
        "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"
    );

    // A project Ready=False: in its team's list with its reason; its card
    // holds the reason and the message, nothing else.
    let page = json(portal.get("/api/v1/components", Some(&mobile)).await).await;
    assert_eq!(listed(&page), ["team-mobile/stolen"]);
    assert_eq!(page["items"][0]["ready"], false);
    assert_eq!(page["items"][0]["reason"], "OwnerNotConfirmed");
    let card = json(
        portal
            .get("/api/v1/components/team-mobile/stolen", Some(&mobile))
            .await,
    )
    .await;
    assert_eq!(card["reason"], "OwnerNotConfirmed");
    assert!(
        card["message"]
            .as_str()
            .unwrap()
            .contains("names \"weebo\" as owner")
    );
    assert!(card["title"].is_null() && card["locations"] == serde_json::json!([]));

    // §6.P.7 / T1: refused for mobile's identity → 404, like an absent one.
    let res = portal
        .get("/api/v1/components/team-weebo/weebodevimage", Some(&mobile))
        .await;
    assert_eq!(res.status(), 404);
    let direct = Api::<Component>::namespaced(as_mobile.clone(), "team-weebo")
        .get("weebodevimage")
        .await;
    assert!(
        matches!(direct, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{direct:?}"
    );
    assert_eq!(
        portal
            .get("/api/v1/components/team-weebo/absent", Some(&mobile))
            .await
            .status(),
        404
    );
    assert_eq!(
        portal
            .get("/api/v1/components/Team_Weebo/x", Some(&mobile))
            .await
            .status(),
        400
    );

    // §6.P.8: shared by a commit → 200 after reconciliation, "shared".
    share(&admin, serde_json::json!(["mobile"])).await;
    pass.run(jiff::Timestamp::now()).await;
    let res = portal
        .get("/api/v1/components/team-weebo/weebodevimage", Some(&mobile))
        .await;
    assert_eq!(res.status(), 200);
    let page = json(portal.get("/api/v1/components", Some(&mobile)).await).await;
    assert_eq!(
        listed(&page),
        ["team-mobile/stolen", "team-weebo/weebodevimage"]
    );
    assert_eq!(page["items"][1]["shared"], true);
    // The reverse commit → 404 again.
    share(&admin, serde_json::Value::Null).await;
    pass.run(jiff::Timestamp::now()).await;
    let res = portal
        .get("/api/v1/components/team-weebo/weebodevimage", Some(&mobile))
        .await;
    assert_eq!(res.status(), 404);
    let page = json(portal.get("/api/v1/components", Some(&mobile)).await).await;
    assert_eq!(listed(&page), ["team-mobile/stolen"]);

    // §6.P.14 (portal side): Public → every user reads it through its copy,
    // listed once under its team; the team sees it once too.
    Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": { "visibility": "Public" } })),
        )
        .await
        .unwrap();
    pass.run(jiff::Timestamp::now()).await;
    let page = json(portal.get("/api/v1/components", Some(&mobile)).await).await;
    assert_eq!(
        listed(&page),
        ["team-mobile/stolen", "team-weebo/weebodevimage"]
    );
    assert_eq!(page["items"][1]["shared"], false);
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&mobile))
            .await,
    )
    .await;
    assert_eq!(
        (card["namespace"].as_str(), card["visibility"].as_str()),
        (Some("team-weebo"), Some("public"))
    );
    let page = json(portal.get("/api/v1/components", Some(&max)).await).await;
    assert_eq!(listed(&page), ["team-weebo/weebodevimage"]);
}
