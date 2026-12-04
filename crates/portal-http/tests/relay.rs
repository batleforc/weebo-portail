//! The relay against a real apiserver (envtest) with the chart's RBAC.
//! - T4 / T15 (envtest half): the same request through the same portal
//!   answers by the caller's identity: `labsso:weebo_user` reads the
//!   bricks, a user outside the group gets `404`. The apiserver decides,
//!   the portal holds no identity (the audit half is §6.P.7, on the cluster).
//! - §6.P.13: an old heartbeat, or no index, raises the "stale" flag.
//! - T9: the CRD refuses a non-https link at write time.
#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::collections::BTreeMap;

use catalog_api::{CatalogIndex, INDEX_NAME, Resource, ResourceSpec, Source};
use common::{TestClients, json, portal};
use k8s_openapi::api::core::v1::{ConfigMap, Namespace};
use kube::api::{ObjectMeta, Patch, PatchParams, PostParams};
use kube::{Api, Client};
use testkit::chart::{apply_rbac, render};
use testkit::envtest::EnvTestCluster;
use testkit::oidc::FakeIssuer;

const DEV: &str = "dev@example.com";
const OUTSIDER: &str = "outsider@example.com";

fn brick(name: &str, sync: &str, link: &str) -> Resource {
    Resource::new(
        name,
        ResourceSpec {
            source: Source::Argocd,
            title: name.into(),
            owner: "weebo_moderator".into(),
            sync: Some(sync.into()),
            health: Some("Healthy".into()),
            link: Some(link.into()),
            relations: Vec::new(),
            relation_warnings: Vec::new(),
            revision: None,
            deployed_at: None,
            deployed_from: None,
        },
    )
}

async fn set_index(admin: &Client, data: Option<BTreeMap<String, String>>) {
    let cm = ConfigMap {
        metadata: ObjectMeta {
            name: Some(INDEX_NAME.into()),
            ..Default::default()
        },
        data: data.or_else(|| Some(BTreeMap::new())),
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

fn beat(at: jiff::Timestamp) -> BTreeMap<String, String> {
    CatalogIndex {
        team_namespaces: vec![],
        heartbeat: BTreeMap::from([("argocd".to_owned(), at)]),
        resync_seconds: 600,
    }
    .to_data()
    .unwrap()
}

#[tokio::test]
async fn the_relay_reads_with_the_callers_identity() {
    let cluster = EnvTestCluster::start().await;
    let admin = cluster.client();
    for name in [
        "portal",
        "catalog-public",
        "catalog-unclaimed",
        "catalog-platform",
    ] {
        let ns = Namespace {
            metadata: ObjectMeta {
                name: Some(name.into()),
                ..Default::default()
            },
            ..Default::default()
        };
        Api::<Namespace>::all(admin.clone())
            .create(&PostParams::default(), &ns)
            .await
            .unwrap();
    }
    apply_rbac(&admin, &render(&[]).unwrap()).await.unwrap();
    let bricks: Api<Resource> = Api::namespaced(admin.clone(), "catalog-public");
    for b in [
        brick(
            "auth",
            "Synced",
            "https://argo.weebo.poc/applications/argocd/auth",
        ),
        brick(
            "eclipse-che",
            "OutOfSync",
            "https://argo.weebo.poc/applications/argocd/eclipse-che",
        ),
    ] {
        bricks.create(&PostParams::default(), &b).await.unwrap();
    }
    set_index(&admin, Some(beat(jiff::Timestamp::now()))).await;

    // T9: the schema refuses a javascript: link outright.
    let hostile = brick("hostile", "Synced", "javascript:alert(1)");
    let err = bricks
        .create(&PostParams::default(), &hostile)
        .await
        .unwrap_err();
    assert!(
        matches!(err, kube::Error::Api(ref s) if s.code == 422),
        "{err:?}"
    );

    let mut clients = TestClients::default();
    clients.0.insert(
        DEV.into(),
        cluster
            .client_as_user("labsso:dev@example.com", &["labsso:weebo_user"])
            .await
            .unwrap(),
    );
    clients.0.insert(
        OUTSIDER.into(),
        cluster
            .client_as_user("labsso:outsider@example.com", &["labsso:other"])
            .await
            .unwrap(),
    );
    let portal = portal(FakeIssuer::start().await, clients).await;

    let dev = portal.login(DEV, &["weebo_user"]).await;
    let res = portal.get("/api/v1/resources", Some(&dev)).await;
    assert_eq!(res.status(), 200);
    let page = json(res).await;
    let names: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["auth", "eclipse-che"]);
    assert_eq!(page["items"][1]["sync"], "OutOfSync");
    assert_eq!(page["catalog"]["stale"], false);
    assert!(page["catalog"]["updatedAt"].is_string());

    // Same request, same portal, another identity: the apiserver refuses,
    // the portal answers 404 like an absent object.
    let outsider = portal.login(OUTSIDER, &["other"]).await;
    let res = portal.get("/api/v1/resources", Some(&outsider)).await;
    assert_eq!(res.status(), 404);
    assert_eq!(json(res).await["error"], "not_found");

    // §6.P.13: the operator stopped 31 minutes ago → stale, and dated.
    let old = jiff::Timestamp::now() - jiff::SignedDuration::from_secs(31 * 60);
    set_index(&admin, Some(beat(old))).await;
    let page = json(portal.get("/api/v1/resources", Some(&dev)).await).await;
    assert_eq!(page["catalog"]["stale"], true);
    assert_eq!(page["catalog"]["updatedAt"], old.to_string());
    assert_eq!(
        page["items"].as_array().unwrap().len(),
        2,
        "the catalog stays readable"
    );

    // An index the operator never filled: stale, undated.
    Api::<ConfigMap>::namespaced(admin.clone(), "catalog-public")
        .delete(INDEX_NAME, &Default::default())
        .await
        .unwrap();
    set_index(&admin, None).await;
    let page = json(portal.get("/api/v1/resources", Some(&dev)).await).await;
    assert_eq!(page["catalog"]["stale"], true);
    assert!(page["catalog"]["updatedAt"].is_null());

    // Back to life: the operator beats again, the banner goes.
    set_index(&admin, Some(beat(jiff::Timestamp::now()))).await;
    let page = json(portal.get("/api/v1/resources", Some(&dev)).await).await;
    assert_eq!(page["catalog"]["stale"], false);
}
