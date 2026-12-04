//! RFC 0008 phase 3, end to end in envtest: the operator's pass (its
//! account, the chart's RBAC and admission, a recorded Forgejo) writes the
//! `CatalogBuild` of a project and its rights; the portal and `kubectl`
//! read it **with each viewer's identity**. Team B is `mobile`; team C is
//! a signed-in user of no team (`other`), who reads the public project.
//! - §6.P.3: a failing `build` → `FAILED 1`, and the portal's link opens
//!   the run on the forge;
//! - §6.P.5: `tabs.build: {visibility: Team, sharedWith: [mobile]}` on a
//!   public project → `mobile` reads the `CatalogBuild`; C reads the
//!   project and gets `Forbidden` on the `CatalogBuild`;
//! - §6.P.6 (refusal): C's card has no Build tab and no `ci`, and
//!   `/build` answers `404`;
//! - §6.P.7, T1 (refusal): the `Component` and its public copy hold no
//!   status name, no `ci` nor `lint`;
//! - §6.P.8 (refusal): a `Team` project with a `Public` tab, or an unknown
//!   tab key, is refused by the apiserver;
//! - §6.P.13: a second identical pass writes nothing;
//! - §6.P.15: the feature off, a pass → no `CatalogBuild`, no Build right;
//! - RFC 0009 blocks 2 and 3: « À faire sur mes projets » and « CI en
//!   échec » of a member show the project; another team's show nothing of
//!   it (T1, T10 of RFC 0009).
//! - §6.P.14, T14 (refusal): an Application labelled for `mobile` on a
//!   repository its descriptor gives to `weebo` → no `CatalogBuild`, no
//!   status call, `OwnerNotConfirmed` on its brick.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::collections::BTreeMap;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_adapters_outbound::{ArgoApplications, KubeCatalog};
use catalog_api::{CatalogBuild, CatalogIndex, Component, INDEX_NAME, LABEL_OWNER, Resource};
use catalog_application::components::{BuildSettings, ComponentPass, ForgeEntry, Mirrors};
use catalog_application::{ApplicationSource, CatalogPass};
use catalog_domain::ArgocdSettings;
use catalog_domain::component::ForgeView;
use common::{TestClients, dashboard, json, portal_with};
use k8s_openapi::api::core::v1::ConfigMap;
use k8s_openapi::api::rbac::v1::RoleBinding;
use kube::api::{
    ApiResource, DynamicObject, GroupVersionKind, ListParams, ObjectMeta, Patch, PatchParams,
    PostParams,
};
use kube::{Api, Client, ResourceExt};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::{HEAD, RecordedForgejo};
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";
const OTHER: &str = "labsso:other@weebo.internal";
const OTHER_MAIL: &str = "other@weebo.internal";

fn settings() -> BuildSettings {
    BuildSettings {
        lint_contexts: vec!["lint".into(), "clippy".into()],
        public_namespace: "catalog-public".into(),
        unclaimed_namespace: "catalog-unclaimed".into(),
        platform_namespace: "catalog-platform".into(),
        platform_projects: Vec::new(),
    }
}

type Pass = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

fn pass(operator: &Client, forge: &RecordedForgejo, build: bool) -> Pass {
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
    .with_build(build.then(settings))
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

fn forbidden<T>(r: Result<T, kube::Error>) -> bool {
    matches!(r, Err(kube::Error::Api(ref s)) if s.code == 403)
}

#[tokio::test]
async fn the_build_tab_is_read_by_who_its_rbac_says() {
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
    let components: Api<Component> = Api::namespaced(admin.clone(), "team-weebo");
    // What the team commits: a public project, its Build for mobile too.
    components
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": {
                "visibility": "Public",
                "tabs": { "build": { "visibility": "Team", "sharedWith": ["mobile"] } }
            } })),
        )
        .await
        .unwrap();
    write_index(&admin).await;
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let mut on = pass(&operator, &forge, true);
    let now: jiff::Timestamp = "2026-11-29T21:00:00Z".parse().unwrap();
    // Twice: the first pass lays the finalizer, then the public copy.
    on.run(now).await;
    let report = on.run(now).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(
        forge
            .seen()
            .iter()
            .any(|l| l.starts_with(&format!("GET {IMAGE}/commits/{HEAD}/status?")))
    );

    // §6.P.3, as kubectl reads it.
    let builds: Api<CatalogBuild> = Api::namespaced(admin.clone(), "team-weebo");
    let build = builds.get("component.weebodevimage").await.unwrap();
    let status = build.status.clone().unwrap();
    assert_eq!((status.failed, status.pending), (Some(1), Some(0)));
    assert_eq!(status.head.as_ref().unwrap().commit, HEAD);
    assert_eq!(build.owner_references()[0].name, "weebodevimage");

    // §6.P.7, T1: no status name, no ci nor lint in the Component or its copy.
    for c in [
        components.get("weebodevimage").await.unwrap(),
        Api::<Component>::namespaced(admin.clone(), "catalog-public")
            .get("team-weebo.weebodevimage")
            .await
            .unwrap(),
    ] {
        let text = serde_json::to_string(&c).unwrap();
        for word in ["clippy", "audit", "\"ci\"", "\"lint\"", "actions/runs"] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }

    // §6.P.5, with each one's own client.
    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let as_other = cluster.client_as_user(OTHER, &[READERS]).await.unwrap();
    Api::<CatalogBuild>::namespaced(as_mobile.clone(), "team-weebo")
        .get("component.weebodevimage")
        .await
        .unwrap();
    Api::<Component>::namespaced(as_other.clone(), "catalog-public")
        .get("team-weebo.weebodevimage")
        .await
        .unwrap();
    assert!(forbidden(
        Api::<CatalogBuild>::namespaced(as_other.clone(), "team-weebo")
            .get("component.weebodevimage")
            .await
    ));
    // Shared by name: mobile cannot list the namespace's Builds.
    assert!(forbidden(
        Api::<CatalogBuild>::namespaced(as_mobile.clone(), "team-weebo")
            .list(&ListParams::default())
            .await
    ));

    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max);
    clients.0.insert(MOBILE_MAIL.into(), as_mobile);
    clients.0.insert(OTHER_MAIL.into(), as_other);
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;
    let other = portal.login(OTHER_MAIL, &["weebo_user"]).await;

    // §6.P.3 on the card: the link opens the run on the forge.
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&max))
            .await,
    )
    .await;
    let statuses = card["build"]["statuses"].as_array().unwrap();
    assert_eq!(statuses[0]["name"], "build");
    assert_eq!(statuses[0]["state"], "failure");
    assert_eq!(
        statuses[0]["link"],
        "https://git.weebo.poc/batleforc-org/WeeboDevImage/actions/runs/42"
    );
    assert_eq!(statuses[1]["lint"], true);
    assert_eq!(card["build"]["checks"][0]["name"], "ci");
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&mobile))
            .await,
    )
    .await;
    assert!(card["build"].is_object(), "{card}");

    // §6.P.6: C sees the card, without the tab nor its checks; /build is 404.
    let res = portal
        .get("/api/v1/components/team-weebo/weebodevimage", Some(&other))
        .await;
    assert_eq!(res.status(), 200);
    let card = json(res).await;
    assert!(card["build"].is_null(), "{card}");
    assert!(
        card["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["name"] != "ci")
    );
    let res = portal
        .get(
            "/api/v1/components/team-weebo/weebodevimage/build",
            Some(&other),
        )
        .await;
    assert_eq!(res.status(), 404);
    let res = portal
        .get(
            "/api/v1/components/team-weebo/weebodevimage/build",
            Some(&max),
        )
        .await;
    assert_eq!(res.status(), 200);

    // RFC 0008 §4.4: the team's « à faire » page counts the Build's ci.
    let todo = json(portal.get("/api/v1/teams/weebo/todo", Some(&max)).await).await;
    let names: Vec<&str> = todo["items"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"ci"), "{todo}");

    // RFC 0009 blocks 2 and 3.
    let home = json(portal.get("/api/v1/me/dashboard", Some(&max)).await).await;
    assert_eq!(home["todo"][0]["name"], "weebodevimage");
    assert_eq!(home["failing"][0]["status"], "build");
    assert_eq!(home["failing"][0]["branch"], "main");
    assert_eq!(
        home["failing"][0]["link"],
        "https://git.weebo.poc/batleforc-org/WeeboDevImage/actions/runs/42"
    );
    for viewer in [&mobile, &other] {
        let home = json(portal.get("/api/v1/me/dashboard", Some(viewer)).await).await;
        let text = home.to_string();
        assert!(!text.contains("weebodevimage"), "{text}");
        assert!(!text.contains("actions/runs"), "{text}");
    }

    // §6.P.13: nothing changed on the forge, nothing written.
    let before_build = builds
        .get("component.weebodevimage")
        .await
        .unwrap()
        .resource_version();
    let before = components
        .get("weebodevimage")
        .await
        .unwrap()
        .resource_version();
    let report = on.run("2026-11-29T21:20:00Z".parse().unwrap()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    let after_build = builds
        .get("component.weebodevimage")
        .await
        .unwrap()
        .resource_version();
    let after = components
        .get("weebodevimage")
        .await
        .unwrap()
        .resource_version();
    assert_eq!(before_build, after_build);
    assert_eq!(before, after);

    // §6.P.8: refused by the apiserver, whoever writes it.
    for spec in [
        serde_json::json!({ "visibility": "Team", "tabs": { "build": { "visibility": "Public" } } }),
        serde_json::json!({ "tabs": { "biuld": { "visibility": "Team" } } }),
        serde_json::json!({ "tabs": { "kyverno.conformite.x": { "visibility": "Team" } } }),
    ] {
        let mut spec = spec;
        spec["locations"] = serde_json::json!([{ "forge": "forgejo", "slug": IMAGE }]);
        let c: Component = serde_json::from_value(serde_json::json!({
            "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "Component",
            "metadata": { "name": "refused" }, "spec": spec
        }))
        .unwrap();
        let r = components.create(&PostParams::default(), &c).await;
        assert!(
            matches!(r, Err(kube::Error::Api(ref s)) if s.code == 422),
            "{r:?}"
        );
    }
    // RFC 0020 §6.4: a plugin's tab is a key of its own.
    let plugin_tab: Component = serde_json::from_value(serde_json::json!({
        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "Component",
        "metadata": { "name": "plugin-tab" },
        "spec": {
            "locations": [{ "forge": "forgejo", "slug": IMAGE }],
            "tabs": { "kyverno.conformite": { "sharedWith": ["mobile"] } }
        }
    }))
    .unwrap();
    components
        .create(&PostParams::default(), &plugin_tab)
        .await
        .unwrap();
    components
        .delete("plugin-tab", &Default::default())
        .await
        .unwrap();

    // §6.P.15: the feature off, a pass: no CatalogBuild, no Build right.
    let mut off = pass(&operator, &forge, false);
    let report = off.run("2026-11-29T22:00:00Z".parse().unwrap()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    for ns in ["team-weebo", "catalog-public"] {
        let left = Api::<CatalogBuild>::namespaced(admin.clone(), ns)
            .list(&ListParams::default())
            .await
            .unwrap();
        assert!(left.items.is_empty(), "{ns}");
    }
    let bindings = Api::<RoleBinding>::namespaced(admin.clone(), "team-weebo")
        .list(&ListParams::default())
        .await
        .unwrap();
    assert!(
        bindings
            .items
            .iter()
            .all(|b| b.role_ref.name != "catalog-build-reader"
                && !b.name_any().starts_with("catalog-tab-build-")),
        "{:?}",
        bindings
            .items
            .iter()
            .map(ResourceExt::name_any)
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_brick_labelled_for_another_team_reads_no_ci() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    let forge = RecordedForgejo::start().await;
    testkit::crds::install(&admin, "argoproj.io", "Application", "applications", true)
        .await
        .unwrap();
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "argoproj.io",
        "v1alpha1",
        "Application",
    ));
    let app: DynamicObject = serde_json::from_value(serde_json::json!({
        "apiVersion": "argoproj.io/v1alpha1", "kind": "Application",
        "metadata": { "name": "spoof", "labels": { LABEL_OWNER: "mobile" } },
        "spec": { "project": "dev", "source": { "repoURL": "https://git.weebo.poc/batleforc-org/WeeboDevImage.git" } }
    }))
    .unwrap();
    Api::<DynamicObject>::namespaced_with(admin.clone(), "argocd", &ar)
        .create(&PostParams::default(), &app)
        .await
        .unwrap();
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let argo = ArgocdSettings {
        namespace: "argocd".into(),
        url: "https://argo.weebo.poc".into(),
    };
    // The bricks first (the Resource exists), then the projects pass.
    let mut bricks = CatalogPass::new(
        ArgoApplications::new(operator.clone(), "argocd"),
        KubeCatalog::new(
            operator.clone(),
            "catalog-public".into(),
            "catalog-unclaimed".into(),
        ),
        argo.clone(),
        600,
    );
    let apps = ArgoApplications::new(operator.clone(), "argocd")
        .list()
        .await
        .unwrap();
    bricks
        .run_listed(
            "2026-11-29T21:00:00Z".parse().unwrap(),
            &[],
            Ok(apps.clone()),
        )
        .await;
    let report = pass(&operator, &forge, true)
        .run_with(
            "2026-11-29T21:00:00Z".parse().unwrap(),
            Some((&apps, &argo)),
        )
        .await;
    assert!(report.errors.is_empty(), "{report:?}");
    for ns in ["team-mobile", "team-weebo", "catalog-platform"] {
        let none = Api::<CatalogBuild>::namespaced(admin.clone(), ns)
            .list(&ListParams::default())
            .await
            .unwrap();
        assert!(none.items.is_empty(), "{ns}");
    }
    let seen = forge.seen();
    assert!(!seen.iter().any(|l| l.contains("/commits/")), "{seen:?}");
    let brick = Api::<Resource>::namespaced(admin.clone(), "catalog-unclaimed")
        .get("spoof")
        .await
        .unwrap();
    let warning = &brick.status.unwrap().conditions[0];
    assert_eq!(warning.type_, "OwnerNotConfirmed");
    assert!(warning.message.contains("not \"mobile\""), "{warning:?}");
}
