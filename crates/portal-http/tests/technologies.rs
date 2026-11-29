//! RFC 0008 phase 2, end to end in envtest: the operator's pass (its
//! account, the chart's RBAC, a recorded Forgejo and a recorded
//! endoflife.date) writes the technologies; the portal reads them with
//! each viewer's identity.
//! - §6.P.1: `kubectl get component weebodevimage -o yaml` holds one entry
//!   per tool of its `mise.lock` at its exact version and one per image of
//!   its `Containerfile`; the portal's card shows the same;
//! - §6.P.2: `FROM rust:latest` → `runtime-pinned` « à surveiller »;
//! - T9: the map of versions follows the project's visibility: a member of
//!   `mobile` gets `404` on the card and on `weebo`'s « à faire » page;
//! - RFC 0008 §15: endoflife.date's data stays out of the portal's answers
//!   while `show_eol` is off (the chart's default).

mod common;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::eol::EndOfLife;
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::{CheckValue, Component, TechSource};
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_application::technologies::{EolSettings, Technologies};
use catalog_domain::component::ForgeView;
use common::{TestClients, json, portal};
use kube::Api;
use testkit::envtest::EnvTestCluster;
use testkit::eol::RecordedEol;
use testkit::forgejo::{HEAD, RecordedForgejo};
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";

#[tokio::test]
async fn technologies_reach_kubectl_and_the_card_of_the_team_only() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    let forge = RecordedForgejo::start().await;
    let source = RecordedEol::start().await;
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let view = ForgeView {
        id: "forgejo".into(),
        host: "git.weebo.poc".into(),
        allowed_owners: vec!["batleforc-org".into()],
    };
    let settings = EolSettings {
        refresh: jiff::SignedDuration::from_hours(24),
        max_age: jiff::SignedDuration::from_hours(168),
        grace_days: 90,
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
    )
    .with_technologies(Some(Technologies::new(
        EndOfLife::new(&source.url, None).unwrap(),
        settings,
    )));
    let report = pass.run("2026-11-29T21:00:00Z".parse().unwrap()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(
        forge
            .seen()
            .iter()
            .any(|r| r.starts_with(&format!("GET {IMAGE}/raw/mise.lock?ref={HEAD}")))
    );

    // §6.P.1, as kubectl reads it.
    let status = Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .get("weebodevimage")
        .await
        .unwrap()
        .status
        .unwrap();
    let lock: Vec<String> = status
        .technologies
        .iter()
        .filter(|t| t.source == TechSource::MiseLock)
        .map(|t| format!("{}={}", t.name, t.version))
        .collect();
    assert_eq!(lock.len(), 13);
    assert!(lock.contains(&"rust=1.99.1".to_owned()) && lock.contains(&"node=26.12.0".to_owned()));
    let images: Vec<String> = status
        .technologies
        .iter()
        .filter(|t| t.source == TechSource::Containerfile)
        .map(|t| format!("{}:{}", t.name, t.version))
        .collect();
    assert_eq!(images, ["rust:1.98-slim-bookworm", "rust:latest"]);
    // §6.P.2.
    let pinned = status
        .checks
        .iter()
        .find(|c| c.name == "runtime-pinned")
        .unwrap();
    assert_eq!(pinned.value, CheckValue::Watch);
    // The recorded source answered: judged, not « inconnu ».
    let eol = status
        .checks
        .iter()
        .find(|c| c.name == "runtime-eol")
        .unwrap();
    assert_ne!(eol.value, CheckValue::Unknown, "{eol:?}");

    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max);
    clients.0.insert(MOBILE_MAIL.into(), as_mobile.clone());
    let portal = portal(FakeIssuer::start().await, clients).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;

    // §6.P.1, on the card: the same entries, each with its source.
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&max))
            .await,
    )
    .await;
    let shown: Vec<String> = card["technologies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| format!("{} {} {}", t["name"], t["version"], t["source"]))
        .collect();
    let written: Vec<String> = status
        .technologies
        .iter()
        .map(|t| format!("\"{}\" \"{}\" \"{}\"", t.name, t.version, t.source.file()))
        .collect();
    assert_eq!(shown, written);
    // RFC 0008 §15: show_eol off → no support, no runtime-eol.
    assert_eq!(card["eolShown"], false);
    assert!(
        card["technologies"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["support"].is_null())
    );
    let names: Vec<&str> = card["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"runtime-pinned") && !names.contains(&"runtime-eol"));

    // T9: another team reads neither the card nor the « à faire » page.
    let res = portal
        .get("/api/v1/components/team-weebo/weebodevimage", Some(&mobile))
        .await;
    assert_eq!(res.status(), 404);
    let res = portal.get("/api/v1/teams/weebo/todo", Some(&mobile)).await;
    assert_eq!(res.status(), 404);
    let direct = Api::<Component>::namespaced(as_mobile, "team-weebo")
        .get("weebodevimage")
        .await;
    assert!(matches!(direct, Err(kube::Error::Api(ref s)) if s.code == 403));
    // The member's page lists the watch, without endoflife.date's check.
    let todo = json(portal.get("/api/v1/teams/weebo/todo", Some(&max)).await).await;
    let checks: Vec<&str> = todo["items"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(checks, ["runtime-pinned"]);
}
