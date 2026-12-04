//! RFC 0019 in the pass: the alerts read before it land in the
//! `CatalogOperations` of their component, written with its links, once;
//! a silent source keeps them `stale` for 24 h; never in a public copy.

use catalog_api::{AlertSeverity, LABEL_OWNER};
use catalog_domain::alerts::{AttachRule, FiringAlert, SourceKind};

use super::interfaces::{ops, with_operations};
use super::*;
use crate::alerts::SourceRead;

fn rule(kind: SourceKind) -> AttachRule {
    AttachRule {
        kind,
        namespace_label: "namespace".into(),
        component_label: "service".into(),
        namespaces: None,
        link_hosts: vec!["alertmanager.weebo.poc".into()],
    }
}

fn settings(sources: &[(&str, SourceKind)]) -> AlertsSettings {
    AlertsSettings {
        sources: sources
            .iter()
            .map(|(id, k)| ((*id).to_owned(), rule(*k)))
            .collect(),
    }
}

fn am(name: &str, ns: &str, service: &str, severity: AlertSeverity) -> FiringAlert {
    FiringAlert {
        name: name.into(),
        severity,
        since: Some("2026-11-30T09:12:00Z".into()),
        summary: Some("errors are high".into()),
        link: Some("https://alertmanager.weebo.poc/#/alerts".into()),
        labels: [
            ("namespace".to_owned(), ns.to_owned()),
            ("service".to_owned(), service.to_owned()),
        ]
        .into(),
    }
}

fn gatus(group: &str, name: &str) -> FiringAlert {
    FiringAlert {
        name: name.into(),
        severity: AlertSeverity::Warning,
        since: None,
        labels: [
            ("group".to_owned(), group.to_owned()),
            ("name".to_owned(), name.to_owned()),
        ]
        .into(),
        ..FiringAlert::default()
    }
}

fn read(id: &str, outcome: Result<Vec<FiringAlert>, String>) -> SourceRead {
    SourceRead {
        id: id.into(),
        outcome,
    }
}

fn ops_of(s: &Store, ns: &str, name: &str) -> CatalogOperationsStatus {
    s.operations.lock().unwrap()[&(ns.to_owned(), name.to_owned())]
        .status
        .clone()
}

const OWN: (&str, &str) = ("team-weebo", "component.weebodevimage");

type Pass<'a> = ComponentPass<&'a Store, &'a FakeForge, NoMirrors>;

fn pass<'a>(s: &'a Store, f: &'a FakeForge, sources: &[(&str, SourceKind)]) -> Pass<'a> {
    ComponentPass::new(s, vec![entry(f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()))
        .with_alerts(Some(settings(sources)))
}

async fn run(p: &mut Pass<'_>, at_: &str, reads: Vec<SourceRead>) -> ComponentReport {
    p.set_alert_reads(reads);
    p.run(at(at_)).await
}

/// §6.P.1: the alert lands on its component, beside its links; two passes
/// more without change write nothing; the source beats.
#[tokio::test]
async fn an_alert_lands_on_its_component_and_is_written_once() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]);
    let fire = || {
        vec![read(
            "am",
            Ok(vec![am(
                "HighErrorRate",
                "team-weebo",
                "weebodevimage",
                AlertSeverity::Critical,
            )]),
        )]
    };
    let r = run(&mut p, "2026-11-30T10:00:00Z", fire()).await;
    assert!(r.errors.is_empty(), "{r:?}");
    assert!(r.beats.contains(&"alerts:am".to_owned()));
    assert!(r.alerts[0].up);
    let st = ops_of(&s, OWN.0, OWN.1);
    assert_eq!(st.alerts.len(), 1);
    assert_eq!(st.alerts[0].name, "HighErrorRate");
    assert_eq!(st.alerts[0].since, "2026-11-30T09:12:00Z");
    assert_eq!(st.links.len(), 1, "one write: links and alerts");
    let writes = *s.operations_writes.lock().unwrap();
    run(&mut p, "2026-11-30T10:05:00Z", fire()).await;
    run(&mut p, "2026-11-30T10:10:00Z", fire()).await;
    assert_eq!(*s.operations_writes.lock().unwrap(), writes);
}

/// Gatus gives no start: first seen, carried, so two passes write once.
#[tokio::test]
async fn two_passes_write_once() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut p = pass(
        &s,
        &f,
        &[
            ("gatus", SourceKind::Gatus),
            ("kuma", SourceKind::UptimeKuma),
        ],
    );
    let kuma = FiringAlert {
        name: "team-weebo/weebodevimage".into(),
        severity: AlertSeverity::Warning,
        labels: [(
            "monitor_name".to_owned(),
            "team-weebo/weebodevimage".to_owned(),
        )]
        .into(),
        ..FiringAlert::default()
    };
    let fire = || {
        vec![
            read("gatus", Ok(vec![gatus("team-weebo", "weebodevimage")])),
            read("kuma", Ok(vec![kuma.clone()])),
        ]
    };
    run(&mut p, "2026-11-30T10:00:00Z", fire()).await;
    let st = ops_of(&s, OWN.0, OWN.1);
    assert_eq!(st.alerts.len(), 2);
    assert!(st.alerts.iter().all(|a| a.since == "2026-11-30T10:00:00Z"));
    let writes = *s.operations_writes.lock().unwrap();
    run(&mut p, "2026-11-30T10:05:00Z", fire()).await;
    assert_eq!(
        *s.operations_writes.lock().unwrap(),
        writes,
        "since did not move"
    );
    assert_eq!(ops_of(&s, OWN.0, OWN.1).alerts, st.alerts);
}

/// §6.P.11: a silent source keeps its alerts, `stale`, under its condition
/// (since when, a cause, no URL); past 24 h they go, the condition stays.
#[tokio::test]
async fn a_silent_source_keeps_its_alerts_stale_for_a_day() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]);
    let one = am(
        "HighErrorRate",
        "team-weebo",
        "weebodevimage",
        AlertSeverity::Critical,
    );
    run(
        &mut p,
        "2026-11-30T10:00:00Z",
        vec![read("am", Ok(vec![one]))],
    )
    .await;
    let r = run(
        &mut p,
        "2026-11-30T11:00:00Z",
        vec![read("am", Err("HTTP 503".into()))],
    )
    .await;
    assert!(!r.alerts[0].up);
    assert!(!r.beats.iter().any(|b| b.starts_with("alerts:")));
    let st = ops_of(&s, OWN.0, OWN.1);
    assert_eq!(st.alerts.len(), 1);
    assert!(st.alerts[0].stale);
    let c = &st.alert_conditions[0];
    assert_eq!(
        (c.type_.as_str(), c.reason.as_str()),
        ("AlertSourceUnreachable", "Unreachable")
    );
    assert_eq!(c.message, "am: HTTP 503");
    assert_eq!(
        c.last_transition_time.as_deref(),
        Some("2026-11-30T11:00:00Z")
    );
    // Still silent the next day: the condition keeps its time, the alerts go.
    run(
        &mut p,
        "2026-12-01T12:00:00Z",
        vec![read("am", Err("timeout".into()))],
    )
    .await;
    let st = ops_of(&s, OWN.0, OWN.1);
    assert!(st.alerts.is_empty());
    assert_eq!(
        st.alert_conditions[0].last_transition_time.as_deref(),
        Some("2026-11-30T11:00:00Z")
    );
    // Back: no condition, the alert again.
    let back = am(
        "HighErrorRate",
        "team-weebo",
        "weebodevimage",
        AlertSeverity::Critical,
    );
    run(
        &mut p,
        "2026-12-01T12:10:00Z",
        vec![read("am", Ok(vec![back]))],
    )
    .await;
    let st = ops_of(&s, OWN.0, OWN.1);
    assert!(st.alert_conditions.is_empty());
    assert!(!st.alerts[0].stale);
}

/// T10: a condition says a short cause and the source's id, never a URL.
#[tokio::test]
async fn conditions_have_no_url() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]);
    run(
        &mut p,
        "2026-11-30T10:00:00Z",
        vec![read("am", Err("SecretUnreadable".into()))],
    )
    .await;
    let c = &ops_of(&s, OWN.0, OWN.1).alert_conditions[0];
    assert_eq!(c.reason, "SecretUnreadable");
    assert!(!c.message.contains("http"), "{c:?}");
}

/// T11: a public tab's copy has no alert field, its own object has them.
#[tokio::test]
async fn public_copy_has_no_alerts() {
    let f = forge();
    let mut c = with_operations(
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        Some(Visibility::Public),
        &[],
    );
    c.spec.visibility = Visibility::Public;
    let s = store(vec![c]);
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]);
    let fire = || {
        vec![read(
            "am",
            Ok(vec![am(
                "X",
                "team-weebo",
                "weebodevimage",
                AlertSeverity::Critical,
            )]),
        )]
    };
    run(&mut p, "2026-11-30T10:00:00Z", fire()).await;
    run(&mut p, "2026-11-30T10:00:00Z", fire()).await;
    assert_eq!(ops_of(&s, OWN.0, OWN.1).alerts.len(), 1);
    let copy = ops_of(&s, "catalog-public", "component.team-weebo.weebodevimage");
    assert!(copy.alerts.is_empty() && copy.alert_conditions.is_empty());
    assert_eq!(copy.links.len(), 1);
}

/// T5: an alert naming no existing component, or a namespace outside the
/// source's `namespaces`, is dropped and counted; the namespace's objects
/// carry the count only.
#[tokio::test]
async fn unmatched_alert_is_dropped() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut sources = settings(&[("am", SourceKind::Alertmanager)]);
    if let Some((_, r)) = sources.sources.first_mut() {
        r.namespaces = Some(["team-weebo".to_owned()].into());
    }
    let mut p = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()))
        .with_alerts(Some(sources));
    let list = vec![
        am("Ghost", "team-weebo", "nobody", AlertSeverity::Critical),
        am(
            "Other",
            "team-mobile",
            "weebodevimage",
            AlertSeverity::Critical,
        ),
        am("Bare", "", "", AlertSeverity::Warning),
    ];
    let r = run(&mut p, "2026-11-30T10:00:00Z", vec![read("am", Ok(list))]).await;
    assert_eq!(r.alerts[0].unmatched, 3);
    let st = ops_of(&s, OWN.0, OWN.1);
    assert!(st.alerts.is_empty());
    assert_eq!(
        st.alerts_unmatched, 1,
        "Ghost only: team-mobile is not allowed"
    );
}

/// §4.2: a brick's alert follows its Application's destination namespace.
#[tokio::test]
async fn brick_alert_follows_destination_namespace() {
    const LOWER: &str = "batleforc-org/weebodevimage";
    let mut f = forge();
    f.files.insert(LOWER.into(), owner("weebo"));
    f.repo.lock().unwrap().insert(LOWER.into(), Ok(meta()));
    let s = store(Vec::new());
    let apps = [ApplicationView {
        destination_namespace: Some("dex-system".into()),
        name: "dex".into(),
        namespace: "argocd".into(),
        repo_urls: vec!["https://git.weebo.poc/batleforc-org/WeeboDevImage.git".into()],
        project: Some("dev".into()),
        labels: [(LABEL_OWNER.to_owned(), "weebo".to_owned())].into(),
        annotations: Default::default(),
        sync: None,
        health: None,
        sources: Vec::new(),
        deployed_at: None,
        images: Vec::new(),
    }];
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]).with_build(Some(BuildSettings {
        lint_contexts: vec!["lint".into()],
        public_namespace: "catalog-public".into(),
        unclaimed_namespace: "catalog-unclaimed".into(),
        platform_namespace: "catalog-platform".into(),
        platform_projects: vec!["infra".into()],
    }));
    p.set_alert_reads(vec![read(
        "am",
        Ok(vec![
            am(
                "DexLatencyHigh",
                "dex-system",
                "dex",
                AlertSeverity::Warning,
            ),
            am("Elsewhere", "kube-system", "dex", AlertSeverity::Warning),
        ]),
    )]);
    let r = p
        .run_with(at("2026-11-30T10:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    let st = ops_of(&s, "team-weebo", "resource.dex");
    assert_eq!(st.alerts.len(), 1);
    assert_eq!(st.alerts[0].name, "DexLatencyHigh");
    assert_eq!(r.alerts[0].unmatched, 1);
}

/// §4.2: two Applications of one name (two Argo CD namespaces): the brick
/// cannot tell which one it is, so it takes no alert from either
/// destination, rather than another team's.
#[tokio::test]
async fn brick_with_an_ambiguous_application_takes_no_alert() {
    const LOWER: &str = "batleforc-org/weebodevimage";
    let mut f = forge();
    f.files.insert(LOWER.into(), owner("weebo"));
    f.repo.lock().unwrap().insert(LOWER.into(), Ok(meta()));
    let s = store(Vec::new());
    let app = |namespace: &str, dest: &str| ApplicationView {
        destination_namespace: Some(dest.into()),
        name: "dex".into(),
        namespace: namespace.into(),
        repo_urls: vec!["https://git.weebo.poc/batleforc-org/WeeboDevImage.git".into()],
        project: Some("dev".into()),
        labels: [(LABEL_OWNER.to_owned(), "weebo".to_owned())].into(),
        annotations: Default::default(),
        sync: None,
        health: None,
        sources: Vec::new(),
        deployed_at: None,
        images: Vec::new(),
    };
    let apps = [
        app("argocd", "dex-system"),
        app("tenant-argocd", "tenant-dex"),
    ];
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]).with_build(Some(BuildSettings {
        lint_contexts: vec!["lint".into()],
        public_namespace: "catalog-public".into(),
        unclaimed_namespace: "catalog-unclaimed".into(),
        platform_namespace: "catalog-platform".into(),
        platform_projects: vec!["infra".into()],
    }));
    p.set_alert_reads(vec![read(
        "am",
        Ok(vec![
            am(
                "DexLatencyHigh",
                "dex-system",
                "dex",
                AlertSeverity::Warning,
            ),
            am(
                "TenantDexDown",
                "tenant-dex",
                "dex",
                AlertSeverity::Critical,
            ),
        ]),
    )]);
    let r = p
        .run_with(at("2026-11-30T10:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    let ops = s.operations.lock().unwrap();
    assert!(ops.contains_key(&("team-weebo".to_owned(), "resource.dex".to_owned())));
    assert!(
        ops.values().all(|o| o.status.alerts.is_empty()),
        "no brick took an alert"
    );
    assert_eq!(r.alerts[0].unmatched, 2);
}

/// §4.2: a failed listing of the CatalogOperations writes none of them:
/// the previous alerts and their 24 h stay as they are.
#[tokio::test]
async fn failed_operations_listing_keeps_stale_alerts() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]);
    let one = am(
        "HighErrorRate",
        "team-weebo",
        "weebodevimage",
        AlertSeverity::Critical,
    );
    run(
        &mut p,
        "2026-11-30T10:00:00Z",
        vec![read("am", Ok(vec![one]))],
    )
    .await;
    let before = ops_of(&s, OWN.0, OWN.1);
    *s.operations_fail.lock().unwrap() = true;
    let r = run(
        &mut p,
        "2026-11-30T11:00:00Z",
        vec![read("am", Err("timeout".into()))],
    )
    .await;
    assert!(r.errors.iter().any(|e| e.contains("catalog operations")));
    assert_eq!(ops_of(&s, OWN.0, OWN.1), before);
}

/// Feature off, or a source taken out: its fields leave at the next pass.
#[tokio::test]
async fn off_or_removed_sources_leave_no_alert() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut p = pass(
        &s,
        &f,
        &[
            ("am", SourceKind::Alertmanager),
            ("gatus", SourceKind::Gatus),
        ],
    );
    run(
        &mut p,
        "2026-11-30T10:00:00Z",
        vec![
            read("am", Err("timeout".into())),
            read("gatus", Ok(vec![gatus("team-weebo", "weebodevimage")])),
        ],
    )
    .await;
    assert_eq!(ops_of(&s, OWN.0, OWN.1).alerts.len(), 1);
    drop(p);
    let mut p = pass(&s, &f, &[("am", SourceKind::Alertmanager)]);
    run(
        &mut p,
        "2026-11-30T10:05:00Z",
        vec![read("am", Ok(Vec::new()))],
    )
    .await;
    let st = ops_of(&s, OWN.0, OWN.1);
    assert!(st.alerts.is_empty() && st.alert_conditions.is_empty());
    drop(p);
    let mut off = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()));
    off.run(at("2026-11-30T10:10:00Z")).await;
    let st = ops_of(&s, OWN.0, OWN.1);
    assert_eq!(st.alerts_unmatched, 0);
    assert!(st.alerts.is_empty());
}
