//! RFC 0007 phase 4, end to end in envtest: the operator lists the CRs of
//! angos, BatleHub and Authentik **with its account** (the chart's read
//! rules, rendered only when a source is on), ties them by label to the
//! confirmed project of `weebo`, and writes the `objects` check (RFC 0008
//! §4.2); the portal shows them with the viewer's identity.
//! - minimal rights: sources off, the operator cannot list these kinds;
//!   on, it lists them and still cannot write them;
//! - threat T12: a CR of `team-mobile` labelled for `weebo`'s project, and
//!   one from a workspace namespace, are not tied.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_adapters_outbound::objects::{KubeObjects, kind_of};
use catalog_api::{Component, LABEL_COMPONENT, Source};
use catalog_application::components::{
    ComponentPass, ForgeEntry, Mirrors, ObjectSource, ObjectsRead,
};
use catalog_domain::component::ForgeView;
use common::{TestClients, json, portal};
use k8s_openapi::api::core::v1::Namespace;
use kube::api::{ApiResource, DynamicObject, GroupVersionKind, Patch, PatchParams, PostParams};
use kube::{Api, Client};
use testkit::chart::{apply_rbac, render};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const TARGET: &str = "team-weebo.weebodevimage";

fn api(client: &Client, source: Source, ns: Option<&str>) -> Api<DynamicObject> {
    let (group, kind) = kind_of(source).unwrap();
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(group, "v1alpha1", kind));
    match ns {
        Some(ns) => Api::namespaced_with(client.clone(), ns, &ar),
        None => Api::all_with(client.clone(), &ar),
    }
}

/// A CR as its operator would leave it: labelled, with its `Ready`.
async fn cr(
    admin: &Client,
    source: Source,
    ns: &str,
    name: &str,
    spec: serde_json::Value,
    ready: &str,
) {
    let (group, kind) = kind_of(source).unwrap();
    let o: DynamicObject = serde_json::from_value(serde_json::json!({
        "apiVersion": format!("{group}/v1alpha1"), "kind": kind,
        "metadata": { "name": name, "labels": { LABEL_COMPONENT: TARGET } },
        "spec": spec,
    }))
    .unwrap();
    let a = api(admin, source, Some(ns));
    a.create(&PostParams::default(), &o).await.unwrap();
    let status = serde_json::json!({ "status": { "conditions": [
        { "type": "Ready", "status": ready, "reason": "Test", "message": "" }
    ]}});
    a.patch_status(name, &PatchParams::default(), &Patch::Merge(&status))
        .await
        .unwrap();
}

#[tokio::test]
async fn the_other_bricks_are_facets_of_the_project_they_name() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    for name in ["angos", "auth"] {
        let ns: Namespace =
            serde_json::from_value(serde_json::json!({ "metadata": { "name": name } })).unwrap();
        Api::<Namespace>::all(admin.clone())
            .create(&PostParams::default(), &ns)
            .await
            .unwrap();
    }
    testkit::crds::install_bricks(&admin).await.unwrap();
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();

    // Sources off (phase2's render): the operator cannot list these kinds.
    for source in [Source::Angos, Source::Batlehub, Source::Authentik] {
        let list = api(&operator, source, None).list(&Default::default()).await;
        assert!(
            matches!(list, Err(kube::Error::Api(ref s)) if s.code == 403),
            "{source:?}: {list:?}"
        );
    }
    apply_rbac(
        &admin,
        &render(&[
            "operator.forgejoCr.enabled=true",
            "operator.angos.enabled=true",
            "operator.batlehub.enabled=true",
            "operator.authentik.enabled=true",
        ])
        .unwrap(),
    )
    .await
    .unwrap();

    cr(
        &admin,
        Source::Angos,
        "angos",
        "weebodevimage",
        serde_json::json!({ "prefix": "weebodevimage" }),
        "True",
    )
    .await;
    let claim = serde_json::json!({ "registry": "npm", "prefix": "@weebo", "group": "oidc:weebo" });
    // T12: labelled from another team's namespace, and from a workspace's.
    cr(
        &admin,
        Source::Batlehub,
        "team-mobile",
        "steal",
        claim.clone(),
        "False",
    )
    .await;
    cr(
        &admin,
        Source::Batlehub,
        "dev-ws-max",
        "from-ws",
        claim,
        "False",
    )
    .await;
    let app = serde_json::json!({ "instanceRef": { "name": "main" }, "name": "Image",
                                  "slug": "image", "provider": { "kind": "proxy" } });
    cr(&admin, Source::Authentik, "auth", "image", app, "False").await;

    let forge = RecordedForgejo::start().await;
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;

    // The operator's pass, its own account only.
    let mut objects = ObjectsRead::new();
    for source in [Source::Angos, Source::Batlehub, Source::Authentik] {
        let src = KubeObjects::new(operator.clone(), source).unwrap();
        objects.insert(src.source(), Some(src.list().await.unwrap()));
    }
    // Read, never written.
    let patch = api(&operator, Source::Angos, Some("angos"))
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(&serde_json::json!({ "metadata": { "labels": { "x": "y" } } })),
        )
        .await;
    assert!(
        matches!(patch, Err(kube::Error::Api(ref s)) if s.code == 403),
        "{patch:?}"
    );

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
    let report = pass.run_all(jiff::Timestamp::now(), None, &objects).await;
    assert!(report.errors.is_empty(), "{report:?}");

    let st = Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .get("weebodevimage")
        .await
        .unwrap()
        .status
        .unwrap();
    let facets: Vec<(&str, &str, Option<&str>)> = st
        .facets
        .iter()
        .map(|f| (f.source.as_str(), f.name.as_str(), f.health.as_deref()))
        .collect();
    assert_eq!(
        facets,
        [
            ("angos", "angos/weebodevimage", Some("Ready")),
            ("authentik", "auth/image", Some("Failed")),
        ]
    );
    let check = st.checks.iter().find(|c| c.name == "objects").unwrap();
    assert_eq!(check.reason, "Failed");

    // The portal, with max's identity: the Déploiement tab lists both.
    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max);
    let portal = portal(FakeIssuer::start().await, clients).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&max))
            .await,
    )
    .await;
    let sources: Vec<&str> = card["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["angos", "authentik"]);
    let objects_check = card["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "objects")
        .unwrap();
    assert_eq!(objects_check["value"], "todo");
}
