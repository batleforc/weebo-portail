//! Alone in its test binary: the meter provider is global, and an
//! instrument built before it is installed stays a no-op.

mod common;

use common::{TestClients, portal};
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
    let portal = portal(FakeIssuer::start().await, TestClients::default()).await;

    assert_eq!(portal.get("/api/v1/me", None).await.status(), 401);
    portal
        .get("/auth/callback?code=s3cr3t-code&state=forged", None)
        .await;
    portal
        .get("/api/v1/components/team-x/secret-name", None)
        .await;

    provider.force_flush().unwrap();
    let text = format!("{:?}", exporter.get_finished_metrics().unwrap());
    for expected in [
        "weebo_portal_http_requests",
        "weebo_portal_http_request_duration",
        "/api/v1/me",
        "/auth/callback",
        "401",
    ] {
        assert!(text.contains(expected), "{expected} missing: {text}");
    }
    for leaked in ["s3cr3t-code", "forged", "secret-name"] {
        assert!(!text.contains(leaked), "{leaked} became a label: {text}");
    }
}
