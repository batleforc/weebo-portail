//! RFC 0008 phase 1, end to end in envtest: the operator reads the Argo CD
//! Applications with its account, ties them to the confirmed project of
//! `weebo` and writes the `argocd` check; the portal reads it **with each
//! viewer's identity**.
//! - « fini quand » of lot 3 (RFC 0007 motivation 1): the « à faire » page
//!   of `weebo` shows `che-user-batleforc-test`, `OutOfSync` / `Degraded`;
//! - the card's Déploiement tab lists the project's Applications;
//! - T9: a member of `mobile` asking for `weebo`'s page gets `404`, the
//!   apiserver having refused **their** listing;
//! - T13: a second identical pass leaves the `Component` untouched
//!   (same `resourceVersion`), and the status counts for `kubectl get`.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::collections::BTreeMap;

use catalog_adapters_outbound::ArgoApplications;
use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::{CatalogIndex, Component, INDEX_NAME, LABEL_COMPONENT};
use catalog_application::ApplicationSource;
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_domain::ArgocdSettings;
use catalog_domain::component::ForgeView;
use common::{TestClients, json, portal};
use k8s_openapi::api::core::v1::{ConfigMap, Namespace};
use kube::api::{
    ApiResource, DynamicObject, GroupVersionKind, ObjectMeta, Patch, PatchParams, PostParams,
};
use kube::{Api, Client, ResourceExt};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";

async fn application(
    admin: &Client,
    name: &str,
    labels: serde_json::Value,
    repo: &str,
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
        "spec": { "source": { "repoURL": repo } },
        "status": { "sync": { "status": sync }, "health": { "status": health } }
    }))
    .unwrap();
    Api::<DynamicObject>::namespaced_with(admin.clone(), "argocd", &ar)
        .create(&PostParams::default(), &app)
        .await
        .unwrap();
}

async fn write_index(admin: &Client) {
    let data = CatalogIndex {
        team_namespaces: vec!["team-mobile".into(), "team-weebo".into()],
        heartbeat: BTreeMap::from([("argocd".to_owned(), jiff::Timestamp::now())]),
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

#[tokio::test]
async fn the_todo_page_of_weebo_shows_the_degraded_application() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    let argocd: Namespace =
        serde_json::from_value(serde_json::json!({ "metadata": { "name": "argocd" } })).unwrap();
    Api::<Namespace>::all(admin.clone())
        .create(&PostParams::default(), &argocd)
        .await
        .unwrap();
    testkit::crds::install(&admin, "argoproj.io", "Application", "applications", true)
        .await
        .unwrap();
    // The Application of RFC 0007 motivation 1, tied by its label; and one
    // tied by the URL of the project's confirmed Forgejo location.
    application(
        &admin,
        "che-user-batleforc-test",
        serde_json::json!({ LABEL_COMPONENT: "team-weebo.weebodevimage" }),
        "https://github.com/batleforc/weebo-si.git",
        "OutOfSync",
        "Degraded",
    )
    .await;
    application(
        &admin,
        "weebodevimage",
        serde_json::json!({}),
        "https://git.weebo.poc/batleforc-org/WeeboDevImage.git",
        "Synced",
        "Healthy",
    )
    .await;
    let forge = RecordedForgejo::start().await;
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;
    write_index(&admin).await;

    // The operator's pass, with its own account only.
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let view = ForgeView {
        id: "forgejo".into(),
        host: "git.weebo.poc".into(),
        allowed_owners: vec!["batleforc-org".into()],
    };
    let mut pass = ComponentPass::new(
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
    );
    let settings = ArgocdSettings {
        namespace: "argocd".into(),
        url: "https://argo.weebo.poc".into(),
    };
    let apps = ArgoApplications::new(operator.clone(), "argocd")
        .list()
        .await
        .unwrap();
    let report = pass
        .run_with(jiff::Timestamp::now(), Some((&apps, &settings)))
        .await;
    assert!(report.errors.is_empty(), "{report:?}");

    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max);
    clients.0.insert(MOBILE_MAIL.into(), as_mobile.clone());
    let portal = portal(FakeIssuer::start().await, clients).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;

    // Lot 3 « fini quand ».
    let res = portal.get("/api/v1/teams/weebo/todo", Some(&max)).await;
    assert_eq!(res.status(), 200);
    let page = json(res).await;
    assert_eq!(page["team"], "weebo");
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let item = &page["items"][0];
    assert_eq!(item["name"], "weebodevimage");
    assert_eq!(item["checks"][0]["name"], "argocd");
    assert_eq!(item["checks"][0]["value"], "todo");
    assert_eq!(item["checks"][0]["reason"], "Degraded");
    assert_eq!(
        item["checks"][0]["message"],
        "che-user-batleforc-test is OutOfSync/Degraded"
    );

    // The card: both Applications in the Déploiement tab, one check.
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&max))
            .await,
    )
    .await;
    let names: Vec<&str> = card["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["che-user-batleforc-test", "weebodevimage"]);
    assert_eq!(
        card["deployments"][1]["link"],
        "https://argo.weebo.poc/applications/argocd/weebodevimage"
    );
    assert_eq!(card["checks"].as_array().unwrap().len(), 1);

    // T9: not a member, no page; the apiserver refused mobile's own listing.
    let res = portal.get("/api/v1/teams/weebo/todo", Some(&mobile)).await;
    assert_eq!(res.status(), 404);
    let direct = Api::<Component>::namespaced(as_mobile, "team-weebo")
        .list(&Default::default())
        .await;
    assert!(
        matches!(direct, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{direct:?}"
    );
    let page = json(portal.get("/api/v1/teams/mobile/todo", Some(&mobile)).await).await;
    assert_eq!(page["items"], serde_json::json!([]));
    for bad in ["Weebo", "team.weebo", &"a".repeat(59)] {
        let res = portal
            .get(&format!("/api/v1/teams/{bad}/todo"), Some(&max))
            .await;
        assert_eq!(res.status(), 400, "{bad}");
    }
    assert_eq!(
        portal.get("/api/v1/teams/weebo/todo", None).await.status(),
        401
    );

    // T13: the counts are in the status for `kubectl get`, and a second
    // identical pass does not write the object again.
    let api = Api::<Component>::namespaced(admin.clone(), "team-weebo");
    let before = api.get("weebodevimage").await.unwrap();
    let summary = before.status.as_ref().unwrap().summary.unwrap();
    assert_eq!((summary.todo, summary.watch, summary.ok), (1, 0, 0));
    pass.run_with(jiff::Timestamp::now(), Some((&apps, &settings)))
        .await;
    let after = api.get("weebodevimage").await.unwrap();
    assert_eq!(after.resource_version(), before.resource_version());
}
