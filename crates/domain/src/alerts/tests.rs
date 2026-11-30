use std::collections::{BTreeMap, BTreeSet};

use catalog_api::AlertSeverity;

use super::*;

fn rule(kind: SourceKind) -> AttachRule {
    AttachRule {
        kind,
        namespace_label: "namespace".into(),
        component_label: "service".into(),
        namespaces: None,
        link_hosts: vec!["alertmanager.weebo.poc".into()],
    }
}

fn firing(labels: &[(&str, &str)]) -> FiringAlert {
    FiringAlert {
        name: "HighErrorRate".into(),
        severity: AlertSeverity::Critical,
        since: Some("2026-11-30T09:12:00Z".into()),
        summary: None,
        link: None,
        labels: labels
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

fn target_of(kind: SourceKind, labels: &[(&str, &str)]) -> Option<(String, String)> {
    target(&firing(labels), &rule(kind))
}

#[test]
fn each_kind_attaches_by_its_own_contract() {
    let want = Some(("team-weebo".to_owned(), "weebo-portail".to_owned()));
    let am = [("namespace", "team-weebo"), ("service", "weebo-portail")];
    assert_eq!(target_of(SourceKind::Alertmanager, &am), want);
    assert_eq!(target_of(SourceKind::Grafana, &am), want);
    let gatus = [("group", "team-weebo"), ("name", "weebo-portail")];
    assert_eq!(target_of(SourceKind::Gatus, &gatus), want);
    let kuma = [("monitor_name", "team-weebo/weebo-portail")];
    assert_eq!(target_of(SourceKind::UptimeKuma, &kuma), want);
    // Missing parts: nothing.
    assert_eq!(target_of(SourceKind::Alertmanager, &am[..1]), None);
    assert_eq!(
        target_of(SourceKind::UptimeKuma, &[("monitor_name", "google")]),
        None
    );
    assert_eq!(
        target_of(SourceKind::UptimeKuma, &[("monitor_name", "/x")]),
        None
    );
    // Labels of another contract are not read.
    assert_eq!(target_of(SourceKind::Gatus, &am), None);
    let mut custom = rule(SourceKind::Alertmanager);
    custom.component_label = "app".into();
    assert_eq!(
        target(
            &firing(&[("namespace", "team-weebo"), ("app", "weebo-portail")]),
            &custom
        ),
        want
    );
}

/// T5: a source with `namespaces` attaches nothing elsewhere.
#[test]
fn alert_outside_source_namespaces_is_dropped() {
    let mut r = rule(SourceKind::Gatus);
    r.namespaces = Some(BTreeSet::from(["team-weebo".to_owned()]));
    let other = firing(&[("group", "team-autre"), ("name", "weebo-portail")]);
    assert_eq!(target(&other, &r), None);
    let mine = firing(&[("group", "team-weebo"), ("name", "weebo-portail")]);
    assert!(target(&mine, &r).is_some());
}

#[test]
fn severities_are_four_words() {
    assert_eq!(severity_of(Some(" Critical ")), AlertSeverity::Critical);
    assert_eq!(severity_of(Some("warning")), AlertSeverity::Warning);
    assert_eq!(severity_of(Some("info")), AlertSeverity::Info);
    assert_eq!(severity_of(Some("page")), AlertSeverity::Unknown);
    assert_eq!(severity_of(None), AlertSeverity::Unknown);
    // The stored enum reads any other word as unknown (tolerant).
    let s: AlertSeverity = serde_json::from_str("\"p1\"").unwrap();
    assert_eq!(s, AlertSeverity::Unknown);
}

/// T6: texts bounded and cleaned, rendered as text by the portal.
#[test]
fn hostile_alert_is_text() {
    let mut a = firing(&[]);
    a.name = format!("<script>alert(1)</script>{}", "x".repeat(300));
    a.summary = Some(format!("{}\u{0007}", "s".repeat(400)));
    let s = stored(
        "am",
        &a,
        "2026-11-30T09:12:00Z".into(),
        &rule(SourceKind::Alertmanager),
    );
    assert!(s.name.starts_with("<script>"));
    assert_eq!(s.name.chars().count(), MAX_NAME);
    assert_eq!(
        s.summary.as_deref().map(|t| t.chars().count()),
        Some(MAX_SUMMARY)
    );
    assert!(!s.stale);
}

#[test]
fn bidi_and_zero_width_are_stripped() {
    let mut a = firing(&[]);
    a.name = "High\u{202E}Error\u{200B}Rate\u{2066}".into();
    a.summary = Some("\u{FEFF}disk\u{200D} slow".into());
    let s = stored("am", &a, "t".into(), &rule(SourceKind::Alertmanager));
    assert_eq!(s.name, "HighErrorRate");
    assert_eq!(s.summary.as_deref(), Some("disk slow"));
}

#[test]
fn link_outside_link_hosts_is_dropped() {
    let hosts = vec!["alertmanager.weebo.poc".to_owned()];
    let ok = "https://alertmanager.weebo.poc/#/alerts?x=1";
    assert_eq!(keep_link(Some(ok), &hosts).as_deref(), Some(ok));
    assert_eq!(
        keep_link(Some("https://ALERTMANAGER.weebo.poc:443/x"), &hosts).as_deref(),
        Some("https://ALERTMANAGER.weebo.poc:443/x")
    );
    for bad in [
        "https://ailleurs.example/x",
        "https://alertmanager.weebo.poc@evil.example/x",
        "http://alertmanager.weebo.poc/x",
        "javascript:alert(1)",
        "https://alertmanager.weebo.poc.evil.example/",
    ] {
        assert_eq!(keep_link(Some(bad), &hosts), None, "{bad}");
    }
    // Empty `link_hosts`: no link at all (closed by default).
    assert_eq!(keep_link(Some(ok), &[]), None);
}

fn alert(severity: AlertSeverity, since: &str, name: &str) -> Alert {
    Alert {
        source: "am".into(),
        name: name.into(),
        severity,
        since: since.into(),
        summary: None,
        link: None,
        stale: false,
    }
}

#[test]
fn bounded_critical_first_then_the_oldest() {
    let mut all = vec![
        alert(
            AlertSeverity::Warning,
            "2026-11-30T06:40:00Z",
            "PodRestarting",
        ),
        alert(
            AlertSeverity::Critical,
            "2026-11-30T09:12:00Z",
            "HighErrorRate",
        ),
        alert(AlertSeverity::Unknown, "2026-11-30T01:00:00Z", "DiskSlow"),
        alert(AlertSeverity::Critical, "2026-11-30T08:00:00Z", "Older"),
    ];
    let (kept, over) = bound(all.clone());
    let names: Vec<&str> = kept.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        ["Older", "HighErrorRate", "PodRestarting", "DiskSlow"]
    );
    assert_eq!(over, 0);
    all.extend((0..20).map(|i| alert(AlertSeverity::Info, "x", &format!("i{i}"))));
    let (kept, over) = bound(all);
    assert_eq!(kept.len(), MAX_ALERTS);
    assert_eq!(over, 8);
}

#[test]
fn source_ids_name_a_route() {
    for ok in ["am", "gatus", "kuma-2", &format!("a{}", "b".repeat(30))] {
        assert!(source_id_ok(ok), "{ok}");
    }
    for bad in [
        "",
        "Am",
        "1am",
        "a_b",
        "a/b",
        &format!("a{}", "b".repeat(31)),
    ] {
        assert!(!source_id_ok(bad), "{bad}");
    }
}

#[test]
fn labels_are_bounded() {
    let many: BTreeMap<String, String> = (0..100)
        .map(|i| (format!("k{i:03}"), "v".to_owned()))
        .collect();
    assert_eq!(bounded_labels(&many).len(), MAX_LABELS);
}

/// T9, decision 15: https on a fixed host, or http inside the cluster only.
#[test]
fn alerts_url_must_be_https_or_svc() {
    for ok in [
        "https://alertmanager.weebo.poc",
        "https://status.weebo.poc:8443/x",
        "http://alertmanager.monitoring.svc:9093",
        "http://gatus.monitoring.svc",
    ] {
        assert!(source_url_ok(ok), "{ok}");
    }
    for bad in [
        "http://alertmanager.weebo.poc",
        "http://169.254.169.254/latest",
        "http://a.b.svc.cluster.local",
        "http://user@am.monitoring.svc",
        "http://am.monitoring.svc:0",
        "http://am.monitoring.svc:99999",
        "https://{x}.weebo.poc",
        "https://user@am.weebo.poc",
        "ftp://am.monitoring.svc",
        "https://",
        &format!("https://am.weebo.poc/{}", "a".repeat(1100)),
    ] {
        assert!(!source_url_ok(bad), "{bad}");
    }
}
