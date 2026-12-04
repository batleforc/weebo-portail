//! RFC 0018 end to end in envtest: the operator's pass (its account, the
//! chart's RBAC, a recorded Forgejo) copies the team's contact from its
//! namespace's annotation into each `Component`; the portal reads it with
//! each viewer's identity.
//! - T4 (refusal): a user of no team reads neither the project nor its
//!   contact.
//!
//! RFC 0017 phase 3: the largest `CatalogOperations` the operator can
//! write is accepted by the apiserver; its `changes` are read under the
//! tab's rights (T3).
//!
//! RFC 0019: an alert read by the pass lands in the project's
//! `CatalogOperations` through a real apiserver; T5 (refusal): a user who
//! does not read the tab gets no alert, from the card nor from the API.

mod common;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::{AlertSeverity, CatalogOperations, Component};
use catalog_application::alerts::SourceRead;
use catalog_application::components::{
    AlertsSettings, ComponentPass, ComponentStore, ForgeEntry, Mirrors, OperationsSettings,
    OperationsWant,
};
use catalog_domain::alerts::{AttachRule, FiringAlert, SourceKind};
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

#[tokio::test]
async fn alerts_follow_operations_rights() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    apply_rbac(
        &admin,
        &render(&[
            "operator.forgejoCr.enabled=true",
            "operator.operations.enabled=true",
        ])
        .unwrap(),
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
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let store = KubeComponents::new(
        operator.clone(),
        "catalog-public".into(),
        "catalog-unclaimed".into(),
    );
    // §6.2: the installed CRD knows the alert fields (crd_knows_alerts).
    assert!(
        KubeComponents::new(
            admin.clone(),
            "catalog-public".into(),
            "catalog-unclaimed".into()
        )
        .crd_knows("catalogoperations.catalog.weebo.io", "alerts")
        .await
        .unwrap()
    );
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let mut pass = ComponentPass::new(
        store,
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
    )
    .with_operations(Some(OperationsSettings {
        links: vec![(
            "Supervision".into(),
            "https://cs.weebo.poc/?s={component}".into(),
        )],
        public_namespace: "catalog-public".into(),
        crd_links: true,
        changelog: true,
    }))
    .with_alerts(Some(AlertsSettings {
        sources: vec![(
            "am".into(),
            AttachRule {
                kind: SourceKind::Alertmanager,
                namespace_label: "namespace".into(),
                component_label: "service".into(),
                namespaces: None,
                link_hosts: vec!["alertmanager.weebo.poc".into()],
            },
        )],
    }));
    pass.set_alert_reads(vec![SourceRead {
        id: "am".into(),
        outcome: Ok(vec![FiringAlert {
            name: "HighErrorRate".into(),
            severity: AlertSeverity::Critical,
            since: Some("2026-11-30T09:12:00Z".into()),
            summary: None,
            link: Some("https://alertmanager.weebo.poc/#/alerts".into()),
            labels: [
                ("namespace".to_owned(), "team-weebo".to_owned()),
                ("service".to_owned(), "weebodevimage".to_owned()),
            ]
            .into(),
        }]),
    }]);
    let report = pass.run("2026-11-30T10:00:00Z".parse().unwrap()).await;
    assert!(report.errors.is_empty(), "{report:?}");

    let o = Api::<CatalogOperations>::namespaced(admin.clone(), "team-weebo")
        .get("component.weebodevimage")
        .await
        .unwrap();
    let st = o.status.unwrap();
    assert_eq!(st.alerts[0].name, "HighErrorRate");
    assert_eq!(st.links.len(), 1);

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
    assert_eq!(
        card["operations"]["alerts"][0]["name"], "HighErrorRate",
        "{card}"
    );
    assert_eq!(card["operations"]["alerts"][0]["severity"], "critical");
    let res = portal.get(path, Some(&other)).await;
    let body = json(res).await.to_string();
    assert!(!body.contains("HighErrorRate"), "{body}");
}

/// RFC 0017 §10.2-§10.3: every field of a `CatalogOperations` at its bound,
/// worst case for JSON (`"` doubles when escaped), as the operator writes
/// it. Its size is printed (`--nocapture`).
fn max_status() -> catalog_api::CatalogOperationsStatus {
    use catalog_api::{
        Alert, Change, ChangeSection, ChangeSource, Condition, DeployVia, MAX_SECTION_BODY,
        MAX_SECTION_TITLE, OperationsLink,
    };
    let url = |c: char| format!("https://x.weebo.poc/{}", c.to_string().repeat(2028));
    let condition = || Condition {
        type_: "ChangelogUnreadable".into(),
        status: "True".into(),
        reason: "ChangelogUnreadable".into(),
        message: "m".repeat(1024),
        last_transition_time: Some("2026-12-03T10:00:00Z".into()),
    };
    let section = || ChangeSection {
        title: "€".repeat(MAX_SECTION_TITLE),
        body: "\"".repeat(MAX_SECTION_BODY),
    };
    catalog_api::CatalogOperationsStatus {
        dashboard_url: Some(url('d')),
        links: (0..8)
            .map(|i| OperationsLink {
                title: format!("{i:<40}"),
                url: url('l'),
            })
            .collect(),
        alerts: (0..16)
            .map(|_| Alert {
                source: "s".repeat(31),
                name: "n".repeat(128),
                severity: AlertSeverity::Critical,
                since: "t".repeat(64),
                summary: Some("\"".repeat(256)),
                link: Some(url('a')),
                stale: true,
            })
            .collect(),
        alerts_truncated: u32::MAX,
        alerts_unmatched: u32::MAX,
        alert_conditions: (0..8).map(|_| condition()).collect(),
        changes: (0..4)
            .map(|i| Change {
                applications: (0..32)
                    .map(|j| format!("{i}{j}{}", "a".repeat(250)))
                    .collect(),
                source: Some(ChangeSource::Changelog),
                via: DeployVia::Commit,
                commit: format!("{i}").repeat(64),
                tracked_ref: Some("r".repeat(255)),
                compare_url: Some(url('c')),
                deployed: Some(section()),
                pending: (0..5).map(|_| section()).collect(),
                pending_truncated: true,
            })
            .collect(),
        change_conditions: (0..8).map(|_| condition()).collect(),
    }
}

#[expect(clippy::unwrap_used, reason = "test setup: a panic is a failed test")]
async fn operations_world() -> (EnvTestCluster, kube::Client) {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    apply_rbac(
        &admin,
        &render(&[
            "operator.forgejoCr.enabled=true",
            "operator.operations.enabled=true",
        ])
        .unwrap(),
    )
    .await
    .unwrap();
    declare(
        &admin,
        "team-weebo",
        "weebodevimage",
        &[("forgejo", IMAGE)],
        &[],
    )
    .await;
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    // A pass: the project ready, its rights and its CatalogOperations.
    let forge = RecordedForgejo::start().await;
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let report = ComponentPass::new(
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
    )
    .with_operations(Some(OperationsSettings {
        links: vec![(
            "Supervision".into(),
            "https://cs.weebo.poc/?s={component}".into(),
        )],
        public_namespace: "catalog-public".into(),
        crd_links: true,
        changelog: true,
    }))
    .run("2026-12-03T10:00:00Z".parse().unwrap())
    .await;
    assert!(report.errors.is_empty(), "{report:?}");
    (cluster, operator)
}

fn want(status: catalog_api::CatalogOperationsStatus) -> OperationsWant {
    OperationsWant {
        namespace: "team-weebo".into(),
        name: "component.weebodevimage".into(),
        target: catalog_api::TabTarget {
            kind: catalog_api::TargetKind::Component,
            namespace: "team-weebo".into(),
            name: "weebodevimage".into(),
        },
        status,
        owner: None,
        public_changes: Vec::new(),
    }
}

/// §10.2: a field past its bound would refuse the whole status, links and
/// alerts with it; the largest the operator writes is accepted, whole.
#[tokio::test]
async fn max_size_operations_is_accepted() {
    let (cluster, operator) = operations_world().await;
    let status = max_status();
    let whole = serde_json::to_vec(&status).unwrap().len();
    let changes = serde_json::to_vec(&status.changes).unwrap().len();
    let plain = 4 * 6 * (catalog_api::MAX_SECTION_TITLE + catalog_api::MAX_SECTION_BODY);
    eprintln!(
        "max CatalogOperations status: {whole} bytes; changes {changes} bytes (worst-case JSON), {plain} bytes of plain text"
    );
    KubeComponents::new(
        operator,
        "catalog-public".into(),
        "catalog-unclaimed".into(),
    )
    .apply_operations(&want(status.clone()))
    .await
    .unwrap();
    let o = Api::<CatalogOperations>::namespaced(cluster.client(), "team-weebo")
        .get("component.weebodevimage")
        .await
        .unwrap();
    assert_eq!(o.status.unwrap(), status, "nothing pruned nor refused");
}

/// T3: the changes are read with the viewer's identity, under
/// `tabs.operations`: one who does not read the tab gets none of their
/// text, from the card nor from the API.
#[tokio::test]
async fn changes_follow_operations_rights() {
    let (cluster, operator) = operations_world().await;
    let mut status = max_status();
    status.changes.truncate(1);
    status.changes[0].deployed = Some(catalog_api::ChangeSection {
        title: "v0.6.0 - 2026-11-30".into(),
        body: "- secret-feature-text".into(),
    });
    KubeComponents::new(
        operator,
        "catalog-public".into(),
        "catalog-unclaimed".into(),
    )
    .apply_operations(&want(status))
    .await
    .unwrap();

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
    let change = &card["operations"]["changes"][0];
    assert_eq!(
        change["deployed"]["body"], "- secret-feature-text",
        "{card}"
    );
    assert_eq!(change["source"], "changelog");
    assert_eq!(change["via"], "commit");
    assert_eq!(
        card["operations"]["changeConditions"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    for p in [path, "/api/v1/components"] {
        let body = json(portal.get(p, Some(&other)).await).await.to_string();
        assert!(!body.contains("secret-feature-text"), "{body}");
    }
}
