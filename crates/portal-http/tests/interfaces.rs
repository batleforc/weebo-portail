//! RFC 0008 phases 4 and 5, end to end in envtest: the operator's pass (its
//! account, the chart's RBAC and admission, a recorded Forgejo) reads the
//! `kind: API` of WeeboDevImage's descriptor and the `IngressRoute`s, and
//! writes the `CatalogOperations`; the portal and `kubectl` read them **with
//! each viewer's identity** (`mobile` reads the Exploitation tab by name,
//! C, a signed-in user of no team, reads the public project only).
//! - §6.P.9, T4 (refusal): `$text: https://169.254.169.254/latest/meta-data`
//!   → no request towards it (the forge is the only host the operator can
//!   reach here, and it is never asked that URL), `api-spec` « inconnu »;
//! - §6.P.10, T4 (refusal): `$text: ../../autre-depot/secret` → no call to
//!   the forge for that path;
//! - T5 (refusal): no byte of the definition read in the `Component`;
//! - T12 (refusal): an `IngressRoute` of another team, labelled for the
//!   project, is not tied; the operator reads routes, never writes one;
//! - phase 5: the link in `component.<name>`; `mobile` reads it, C gets
//!   `Forbidden` and a card without the tab; off, a pass sweeps it all.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_adapters_outbound::routes::KubeRoutes;
use catalog_api::{CatalogOperations, Component, SpecState};
use catalog_application::components::{
    ComponentPass, ForgeEntry, Mirrors, ObjectsRead, OperationsSettings, RouteSource,
};
use catalog_domain::component::ForgeView;
use common::{TestClients, json, portal_with};
use k8s_openapi::api::rbac::v1::RoleBinding;
use kube::api::{
    ApiResource, DynamicObject, GroupVersionKind, ListParams, Patch, PatchParams, PostParams,
};
use kube::{Api, Client, ResourceExt};
use testkit::chart::{apply_rbac, render};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::{HEAD, RecordedForgejo};
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";
const OTHER: &str = "labsso:other@weebo.internal";
const OTHER_MAIL: &str = "other@weebo.internal";

type Pass = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

fn pass(operator: &Client, forge: &RecordedForgejo, on: bool) -> Pass {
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
    .with_interfaces(on)
    .with_operations(on.then(|| OperationsSettings {
        links: vec![
            (
                "Supervision".into(),
                "https://clickstack.weebo.poc/search?service={component}".into(),
            ),
            (
                "Grafana".into(),
                "https://grafana.weebo.poc/d/app?var-ns={namespace}&var-app={component}".into(),
            ),
        ],
        public_namespace: "catalog-public".into(),
        crd_links: true,
        changelog: true,
    }))
}

fn ingressroutes(client: &Client, ns: &str) -> Api<DynamicObject> {
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "traefik.io",
        "v1alpha1",
        "IngressRoute",
    ));
    Api::namespaced_with(client.clone(), ns, &ar)
}

async fn route(admin: &Client, ns: &str, host: &str) {
    let o: DynamicObject = serde_json::from_value(serde_json::json!({
        "apiVersion": "traefik.io/v1alpha1", "kind": "IngressRoute",
        "metadata": { "name": "web", "namespace": ns,
                      "labels": { "catalog.weebo.io/component": "team-weebo.weebodevimage" } },
        "spec": { "entryPoints": ["websecure"],
                  "routes": [{ "kind": "Rule", "match": format!("Host(`{host}`)"),
                               "services": [{ "name": "web", "port": 80 }] }] }
    }))
    .unwrap();
    ingressroutes(admin, ns)
        .create(&PostParams::default(), &o)
        .await
        .unwrap();
}

fn forbidden<T>(r: Result<T, kube::Error>) -> bool {
    matches!(r, Err(kube::Error::Api(ref s)) if s.code == 403)
}

#[tokio::test]
async fn interfaces_are_read_inside_the_repository_and_operations_by_their_rbac() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    apply_rbac(
        &admin,
        &render(&[
            "operator.forgejoCr.enabled=true",
            "operator.interfaces.enabled=true",
            "operator.operations.enabled=true",
        ])
        .unwrap(),
    )
    .await
    .unwrap();
    testkit::crds::install_ingressroute(&admin).await.unwrap();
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
    components
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": {
                "visibility": "Public",
                "tabs": { "operations": { "visibility": "Team", "sharedWith": ["mobile"] } }
            } })),
        )
        .await
        .unwrap();
    route(&admin, "team-weebo", "image.weebo.poc").await;
    // T12: labelled for weebo's project from mobile's namespace.
    route(&admin, "team-mobile", "spoof.weebo.poc").await;

    // The operator's own account: it lists the routes, never writes one.
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let routes = KubeRoutes::new(operator.clone()).list().await.unwrap();
    assert_eq!(routes.len(), 2);
    assert!(forbidden(
        ingressroutes(&operator, "team-weebo")
            .patch(
                "web",
                &PatchParams::default(),
                &Patch::Merge(serde_json::json!({ "metadata": { "labels": { "x": "y" } } })),
            )
            .await
    ));

    let mut on = pass(&operator, &forge, true);
    let now: jiff::Timestamp = "2026-11-29T21:00:00Z".parse().unwrap();
    // Twice: the first pass lays the finalizer, then the public copies.
    for _ in 0..2 {
        let report = on
            .run_full(now, None, &ObjectsRead::new(), Some(&routes))
            .await;
        assert!(report.errors.is_empty(), "{report:?}");
    }

    // §6.P.9, §6.P.10, T4: only the path inside the repository was asked.
    let seen = forge.seen();
    assert!(
        seen.iter()
            .any(|l| l.starts_with(&format!("GET {IMAGE}/raw/docs/openapi.yaml?ref={HEAD}"))),
        "{seen:?}"
    );
    for word in ["169.254", "meta-data", "autre-depot", "secret", ".."] {
        assert!(!seen.iter().any(|l| l.contains(word)), "{word}: {seen:?}");
    }

    // As kubectl reads it (admin).
    let c = components.get("weebodevimage").await.unwrap();
    let status = c.status.clone().unwrap();
    let specs: Vec<(&str, SpecState)> = status
        .interfaces
        .iter()
        .map(|i| (i.name.as_str(), i.spec))
        .collect();
    assert_eq!(
        specs,
        [
            ("weebodevimage-api", SpecState::Readable),
            ("metadata-service", SpecState::Unknown),
            ("other-repository", SpecState::Unknown),
        ]
    );
    let api_spec = status.checks.iter().find(|k| k.name == "api-spec").unwrap();
    assert_eq!(api_spec.reason, "SpecNotRead");
    // T12: mobile's route is not tied.
    assert_eq!(status.exposed_hosts, ["image.weebo.poc"]);
    // T5: no byte of the definition in the cluster.
    let text = serde_json::to_string(&c).unwrap();
    assert!(!text.contains("definition-marker-T5"), "{text}");

    // Phase 5, as kubectl reads it, with each one's client.
    let ops: Api<CatalogOperations> = Api::namespaced(admin.clone(), "team-weebo");
    let o = ops.get("component.weebodevimage").await.unwrap();
    assert_eq!(
        o.status.clone().unwrap().dashboard_url.as_deref(),
        Some("https://clickstack.weebo.poc/search?service=weebodevimage")
    );
    assert_eq!(o.owner_references()[0].name, "weebodevimage");
    let as_max = cluster.client_as_user(MAX, &[READERS]).await.unwrap();
    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    let as_other = cluster.client_as_user(OTHER, &[READERS]).await.unwrap();
    Api::<CatalogOperations>::namespaced(as_mobile.clone(), "team-weebo")
        .get("component.weebodevimage")
        .await
        .unwrap();
    assert!(forbidden(
        Api::<CatalogOperations>::namespaced(as_other.clone(), "team-weebo")
            .get("component.weebodevimage")
            .await
    ));
    assert!(forbidden(
        Api::<CatalogOperations>::namespaced(as_mobile.clone(), "team-weebo")
            .list(&ListParams::default())
            .await
    ));

    let mut clients = TestClients::default();
    clients.0.insert(MAX_MAIL.into(), as_max);
    clients.0.insert(MOBILE_MAIL.into(), as_mobile);
    clients.0.insert(OTHER_MAIL.into(), as_other);
    let portal = portal_with(FakeIssuer::start().await, clients, None).await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;
    let other = portal.login(OTHER_MAIL, &["weebo_user"]).await;
    let path = "/api/v1/components/team-weebo/weebodevimage";
    let card = json(portal.get(path, Some(&max)).await).await;
    assert_eq!(card["interfaces"].as_array().unwrap().len(), 3);
    assert_eq!(card["interfaces"][0]["path"], "docs/openapi.yaml");
    assert_eq!(card["interfaces"][0]["spec"], "readable");
    assert_eq!(
        card["interfaces"][1]["link"],
        "https://169.254.169.254/latest/meta-data"
    );
    assert_eq!(card["exposedHosts"], serde_json::json!(["image.weebo.poc"]));
    assert_eq!(
        card["operations"]["dashboardUrl"],
        "https://clickstack.weebo.poc/search?service=weebodevimage"
    );
    // RFC 0018 §6.P.1: the links through a real apiserver, `{namespace}` filled.
    assert_eq!(
        card["operations"]["links"],
        serde_json::json!([
            {"title": "Supervision", "url": "https://clickstack.weebo.poc/search?service=weebodevimage"},
            {"title": "Grafana", "url": "https://grafana.weebo.poc/d/app?var-ns=team-weebo&var-app=weebodevimage"},
        ])
    );
    let card = json(portal.get(path, Some(&mobile)).await).await;
    assert!(card["operations"].is_object(), "{card}");
    // C reads the public project, its Interfaces, not its Exploitation.
    let res = portal.get(path, Some(&other)).await;
    assert_eq!(res.status(), 200);
    let card = json(res).await;
    assert!(card["operations"].is_null(), "{card}");
    assert_eq!(card["interfaces"].as_array().unwrap().len(), 3);

    // Off, a pass: no CatalogOperations, no Exploitation right, nothing of
    // the Interfaces left in the status.
    let mut off = pass(&operator, &forge, false);
    let report = off.run("2026-11-29T22:00:00Z".parse().unwrap()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    for ns in ["team-weebo", "catalog-public"] {
        let left = Api::<CatalogOperations>::namespaced(admin.clone(), ns)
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
            .all(|b| b.role_ref.name != "catalog-operations-reader"
                && !b.name_any().starts_with("catalog-tab-operations-")),
        "{:?}",
        bindings
            .items
            .iter()
            .map(ResourceExt::name_any)
            .collect::<Vec<_>>()
    );
    let status = components
        .get("weebodevimage")
        .await
        .unwrap()
        .status
        .unwrap();
    assert!(status.interfaces.is_empty() && status.exposed_hosts.is_empty());
}
