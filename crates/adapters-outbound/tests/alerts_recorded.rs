//! RFC 0019 §14 against recorded sources (`testkit::alerts`): each adapter
//! reads its tool's answer; threats T7 (a huge or broken answer gives no
//! alert, a short cause) and T8 (no body, no token, no URL in a cause).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helper: a panic is a failed test"
)]

use catalog_adapters_outbound::alerts::{Auth, HttpAlertSource};
use catalog_api::AlertSeverity;
use catalog_application::alerts::AlertSource;
use catalog_domain::alerts::SourceKind;
use testkit::alerts::{RecordedAlerts, TOKEN};

fn source(kind: SourceKind, base: &str, auth: Auth) -> HttpAlertSource {
    HttpAlertSource::new(kind, base, auth).unwrap()
}

#[tokio::test]
async fn alertmanager_firing_alerts_are_read_with_its_token() {
    let rec = RecordedAlerts::start().await;
    let am = source(
        SourceKind::Alertmanager,
        &format!("{}/ok", rec.url),
        Auth::Bearer(TOKEN.into()),
    );
    let alerts = am.firing().await.unwrap();
    assert_eq!(alerts.len(), 2);
    assert_eq!(alerts[0].name, "HighErrorRate");
    assert_eq!(alerts[0].severity, AlertSeverity::Critical);
    assert_eq!(alerts[0].since.as_deref(), Some("2026-11-30T09:12:00.000Z"));
    assert_eq!(alerts[0].summary.as_deref(), Some("5xx above 5 %"));
    assert_eq!(alerts[0].labels["service"], "weebo-portail");
    assert_eq!(alerts[1].severity, AlertSeverity::Unknown);
    assert_eq!(
        rec.seen(),
        ["GET /ok/api/v2/alerts?active=true&silenced=false&inhibited=false auth=yes"]
    );
    // Without the token: refused by the source, a short cause.
    let anonymous = source(
        SourceKind::Alertmanager,
        &format!("{}/ok", rec.url),
        Auth::None,
    );
    assert_eq!(anonymous.firing().await.unwrap_err(), "HTTP 401");
}

/// T7: an answer past 4 MiB, or not JSON, gives no alert.
#[tokio::test]
async fn huge_source_answer_is_refused() {
    let rec = RecordedAlerts::start().await;
    let auth = || Auth::Bearer(TOKEN.into());
    let huge = source(
        SourceKind::Alertmanager,
        &format!("{}/huge", rec.url),
        auth(),
    );
    assert_eq!(huge.firing().await.unwrap_err(), "answer too large");
    let html = source(
        SourceKind::Alertmanager,
        &format!("{}/notjson", rec.url),
        auth(),
    );
    assert_eq!(html.firing().await.unwrap_err(), "unexpected answer");
}

/// T8: the cause of a failure is its code: never the body (which names the
/// token here), the token, nor the URL.
#[tokio::test]
async fn source_error_has_no_body_nor_token() {
    let rec = RecordedAlerts::start().await;
    let failing = source(
        SourceKind::Alertmanager,
        &format!("{}/fail", rec.url),
        Auth::Bearer(TOKEN.into()),
    );
    let cause = failing.firing().await.unwrap_err();
    assert_eq!(cause, "HTTP 500");
    assert!(!cause.contains(TOKEN) && !cause.contains("127.0.0.1"));
    let down = source(
        SourceKind::Alertmanager,
        "http://127.0.0.1:9",
        Auth::Bearer(TOKEN.into()),
    );
    let cause = down.firing().await.unwrap_err();
    assert_eq!(cause, "transport error");
    // A secret that could not be read at start: the source says only that.
    let disabled = HttpAlertSource::disabled(SourceKind::Alertmanager);
    assert_eq!(disabled.firing().await.unwrap_err(), "SecretUnreadable");
}

/// §6.P.7 (recorded, to confirm on Gatus 5.38): an endpoint whose last
/// result failed is a `warning`, attached by `group` and `name`; one whose
/// last result passed, or that has none, is not.
#[tokio::test]
async fn gatus_failing_endpoints_are_alerts() {
    let rec = RecordedAlerts::start().await;
    let gatus = source(
        SourceKind::Gatus,
        &format!("{}/ok", rec.url),
        Auth::Bearer(TOKEN.into()),
    );
    let alerts = gatus.firing().await.unwrap();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].name, "weebo-portail");
    assert_eq!(alerts[0].severity, AlertSeverity::Warning);
    assert_eq!(alerts[0].since, None, "first seen, set by the pass");
    assert_eq!(alerts[0].labels["group"], "team-weebo");
    assert_eq!(alerts[0].summary.as_deref(), Some("HTTP 503"));
    assert_eq!(rec.seen(), ["GET /ok/api/v1/endpoints/statuses auth=yes"]);
}

/// Decision 7: Grafana's path as the RFC names it, behind its source.
#[tokio::test]
async fn grafana_reads_its_builtin_alertmanager() {
    let rec = RecordedAlerts::start().await;
    let grafana = source(
        SourceKind::Grafana,
        &format!("{}/ok", rec.url),
        Auth::Bearer(TOKEN.into()),
    );
    assert_eq!(grafana.firing().await.unwrap().len(), 2);
    assert_eq!(
        rec.seen(),
        [
            "GET /ok/api/alertmanager/grafana/api/v2/alerts?active=true&silenced=false&inhibited=false auth=yes"
        ]
    );
}

/// §6.P.8: a monitor down is a `warning` named by its `monitor_name`; one
/// up is not; `google` comes back too, the pass counts it unmatched. Its
/// API key goes as a basic password.
#[tokio::test]
async fn uptime_kuma_monitors_down_are_alerts() {
    let rec = RecordedAlerts::start().await;
    let kuma = source(
        SourceKind::UptimeKuma,
        &format!("{}/ok", rec.url),
        Auth::BasicPassword(TOKEN.into()),
    );
    let alerts = kuma.firing().await.unwrap();
    let names: Vec<&str> = alerts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["team-weebo/weebo-portail", "google"]);
    assert_eq!(alerts[0].labels["monitor_name"], "team-weebo/weebo-portail");
    assert_eq!(rec.seen(), ["GET /ok/metrics auth=yes"]);
    // A page that is not the exposition format: refused, a short cause.
    let html = source(
        SourceKind::UptimeKuma,
        &format!("{}/notjson", rec.url),
        Auth::BasicPassword(TOKEN.into()),
    );
    assert_eq!(html.firing().await.unwrap_err(), "unexpected answer");
}
