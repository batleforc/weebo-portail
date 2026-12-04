//! RFC 0020 phase 3, end to end in envtest: a test plugin with one tab on
//! a component. The operator's pass (its account, the chart's RBAC and
//! admission) writes the `CatalogPanel` and its rights; the portal reads
//! it **with each viewer's identity**.
//! - a member of the team reads the tab, its links `https://` only;
//! - `tabs."test.panel": {visibility: Team, sharedWith: [mobile]}` → mobile
//!   reads it by name, not the namespace's other panels;
//! - a signed-in user of no team: the card has no such tab, the route 404;
//! - a tab of a plugin the portal does not enable: 404 without a read;
//! - the plugin answers nothing more: the panel is swept.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::panel::{BlockKind, CatalogPanel, PanelBlock, PanelItem};
use catalog_api::{CatalogPanelStatus, Component};
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_application::plugins::{ComponentFacts, PluginChecks, Running};
use catalog_domain::component::ForgeView;
use common::{TestClients, json, portal_edit};
use kube::api::{ListParams, Patch, PatchParams};
use kube::{Api, Client};
use portal_http::routes::panels::{PluginTab, PluginView};
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::oidc::FakeIssuer;
use testkit::world::{IMAGE, MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

const MAX_MAIL: &str = "max@weebo.internal";
const MOBILE_MAIL: &str = "mobile-test@weebo.internal";
const OTHER: &str = "labsso:other@weebo.internal";
const OTHER_MAIL: &str = "other@weebo.internal";
const PANEL: &str = "weebodevimage.test.panel";

/// One tab, `panel`, while `on`; then no tab at all.
struct TestPlugin(Arc<AtomicBool>);

impl Running for TestPlugin {
    fn component_panels(
        &self,
        _: &ComponentFacts<'_>,
    ) -> Option<Vec<(String, CatalogPanelStatus)>> {
        if !self.0.load(Ordering::SeqCst) {
            return Some(Vec::new());
        }
        let item = |label: &str, url: &str| PanelItem {
            label: label.into(),
            value: None,
            unit: None,
            url: Some(url.into()),
        };
        Some(vec![(
            "panel".into(),
            CatalogPanelStatus {
                blocks: vec![PanelBlock {
                    kind: BlockKind::Links,
                    title: Some("Liens".into()),
                    body: None,
                    items: vec![item("ok", "https://sonar.weebo.poc/p")],
                    columns: Vec::new(),
                    rows: Vec::new(),
                    checks: Vec::new(),
                }],
                observed_at: Some("2026-12-04T10:00:00Z".into()),
                source: Some("test".into()),
                error: None,
            },
        )])
    }
}

type Pass = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

fn pass(operator: &Client, forge: &RecordedForgejo, on: &Arc<AtomicBool>) -> Pass {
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
    .with_plugins(vec![PluginChecks {
        id: "test".into(),
        declared: Vec::new(),
        tabs: vec!["panel".into()],
        running: Box::new(TestPlugin(on.clone())),
    }])
}

#[tokio::test]
async fn a_plugin_tab_is_read_by_who_its_rbac_says() {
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
    Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .patch(
            "weebodevimage",
            &PatchParams::default(),
            &Patch::Merge(serde_json::json!({ "spec": {
                "visibility": "Public",
                "tabs": { "test.panel": { "visibility": "Team", "sharedWith": ["mobile"] } }
            } })),
        )
        .await
        .unwrap();
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let on = Arc::new(AtomicBool::new(true));
    let mut p = pass(&operator, &forge, &on);
    let now: jiff::Timestamp = "2026-12-04T10:00:00Z".parse().unwrap();
    // Twice: the first pass lays the finalizer, then the public copy.
    p.run(now).await;
    let report = p.run(now).await;
    assert!(report.errors.is_empty(), "{report:?}");
    let panels: Api<CatalogPanel> = Api::namespaced(admin.clone(), "team-weebo");
    assert_eq!(
        panels
            .get(PANEL)
            .await
            .unwrap()
            .metadata
            .owner_references
            .unwrap()[0]
            .name,
        "weebodevimage"
    );

    let as_mobile = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    // Shared by name: mobile cannot list the namespace's panels.
    assert!(matches!(
        Api::<CatalogPanel>::namespaced(as_mobile.clone(), "team-weebo")
            .list(&ListParams::default())
            .await,
        Err(kube::Error::Api(ref s)) if s.code == 403
    ));
    let mut clients = TestClients::default();
    clients.0.insert(
        MAX_MAIL.into(),
        cluster.client_as_user(MAX, &[READERS]).await.unwrap(),
    );
    clients.0.insert(MOBILE_MAIL.into(), as_mobile);
    clients.0.insert(
        OTHER_MAIL.into(),
        cluster.client_as_user(OTHER, &[READERS]).await.unwrap(),
    );
    let portal = portal_edit(FakeIssuer::start().await, clients, |s| {
        s.plugins = Arc::new(vec![PluginView {
            id: "test".into(),
            title: "Test".into(),
            tabs: vec![PluginTab {
                id: "panel".into(),
                title: "Panneau".into(),
            }],
        }]);
    })
    .await;
    let max = portal.login(MAX_MAIL, &["weebo_user"]).await;
    let mobile = portal.login(MOBILE_MAIL, &["weebo_user"]).await;
    let other = portal.login(OTHER_MAIL, &["weebo_user"]).await;

    let me = json(portal.get("/api/v1/me", Some(&max)).await).await;
    assert_eq!(me["plugins"][0]["tabs"][0]["id"], "panel");
    for who in [&max, &mobile] {
        let card = json(
            portal
                .get("/api/v1/components/team-weebo/weebodevimage", Some(who))
                .await,
        )
        .await;
        assert_eq!(card["panels"], serde_json::json!(["test.panel"]), "{card}");
        let tab = json(
            portal
                .get(
                    "/api/v1/components/team-weebo/weebodevimage/panels/test/panel",
                    Some(who),
                )
                .await,
        )
        .await;
        assert_eq!(tab["blocks"][0]["type"], "links");
        assert_eq!(
            tab["blocks"][0]["items"][0]["url"],
            "https://sonar.weebo.poc/p"
        );
    }

    // The other team: the public card, no tab; the route says nothing more.
    let card = json(
        portal
            .get("/api/v1/components/team-weebo/weebodevimage", Some(&other))
            .await,
    )
    .await;
    assert_eq!(card["panels"], serde_json::json!([]), "{card}");
    let res = portal
        .get(
            "/api/v1/components/team-weebo/weebodevimage/panels/test/panel",
            Some(&other),
        )
        .await;
    assert_eq!(res.status(), 404);
    // A plugin the portal does not enable.
    let res = portal
        .get(
            "/api/v1/components/team-weebo/weebodevimage/panels/nope/panel",
            Some(&max),
        )
        .await;
    assert_eq!(res.status(), 404);

    // The plugin stops answering the tab: swept.
    on.store(false, Ordering::SeqCst);
    let report = p.run(now).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(matches!(
        panels.get(PANEL).await,
        Err(kube::Error::Api(ref s)) if s.code == 404
    ));
}
