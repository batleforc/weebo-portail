//! Alone in its test binary: the meter provider is global, and an
//! instrument built before it is installed stays a no-op.

mod common;

use common::{Seen, TestClients, dashboard, log_apiserver, portal_edit, self_service_phase2};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, SdkMeterProvider};
use testkit::oidc::FakeIssuer;

/// A request is counted by its route's template, method and status; its
/// path and query never become a label (threat T16).
#[tokio::test(flavor = "multi_thread")]
async fn a_request_is_counted_by_its_route_template() {
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_periodic_exporter(exporter.clone())
        .build();
    opentelemetry::global::set_meter_provider(provider.clone());
    let dir = std::env::temp_dir().join(format!("portal-metrics-{}", std::process::id()));
    let ss = self_service_phase2("https://git.invalid", &dir, false);
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), log_apiserver(Seen::default()));
    let portal = portal_edit(FakeIssuer::start().await, clients, |s| {
        s.self_service = Some(std::sync::Arc::new(ss));
        s.dashboard = Some(std::sync::Arc::new(dashboard()));
    })
    .await;
    // RFC 0007 and 0009 §10.1: a sign-in, the apiserver requests made as
    // the viewer, a clone check and its diagnostic, never a name.
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;
    for name in ["cloned", "refused"] {
        portal
            .get(
                &format!("/api/v1/me/workspaces/{name}/clone-check"),
                Some(&max),
            )
            .await;
    }

    assert_eq!(portal.get("/api/v1/me", None).await.status(), 401);
    portal
        .get("/auth/callback?code=s3cr3t-code&state=forged", None)
        .await;
    portal
        .get("/api/v1/components/team-x/secret-name", None)
        .await;
    // RFC 0012 T7: a flow back from Forgejo is counted by outcome; without
    // its cookie the target is `unknown`, never what the query carried.
    portal
        .get("/auth/forgejo/callback?code=fj-c0de&state=fj-state", None)
        .await;

    provider.force_flush().unwrap();
    let text = format!("{:?}", exporter.get_finished_metrics().unwrap());
    for expected in [
        "weebo_portal_http_requests",
        "weebo_portal_http_request_duration",
        "/api/v1/me",
        "/auth/callback",
        "401",
        "weebo_portal_selfservice_pull_requests",
        "expired",
        "unknown",
        "weebo_portal_logins",
        "success",
        "invalid",
        "weebo_portal_kube_requests",
        "\"list\"",
        "weebo_portal_log_reads",
        "\"read\"",
        "\"refused\"",
        "weebo_portal_diagnostics",
        "clone-volume-full",
    ] {
        assert!(text.contains(expected), "{expected} missing: {text}");
    }
    for leaked in [
        "s3cr3t-code",
        "forged",
        "secret-name",
        "fj-c0de",
        "fj-state",
        "max@weebo.internal",
        "dev-ws-max",
        "cloned",
    ] {
        assert!(!text.contains(leaked), "{leaked} became a label: {text}");
    }
}
