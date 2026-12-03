//! RFC 0019 §6.3, without a cluster: `/me/dashboard` reads the alerts
//! **after** the projects and the builds, on a budget of its own, so the
//! existing blocks lose nothing; `info` never enters the block; a refused
//! list gives no alert from there; the block is sorted (critical, then the
//! oldest) before it is cut.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use common::{TestClients, dashboard, json, portal_with};
use testkit::oidc::FakeIssuer;

type Seen = Arc<Mutex<Vec<String>>>;

/// 150 team namespaces in the index; each lists nothing but its
/// `CatalogOperations` (a critical and an info alert); `team-refused`
/// refuses its list.
fn recorder(seen: Seen) -> kube::Client {
    let service = tower::service_fn(move |req: Request<kube::client::Body>| {
        let seen = seen.clone();
        async move {
            let path = req.uri().path().to_owned();
            seen.lock().unwrap().push(path.clone());
            let ok = |v: serde_json::Value| {
                Ok::<_, Infallible>(Response::new(Body::from(v.to_string())))
            };
            if path.ends_with("/configmaps/catalog-index") {
                let teams: Vec<String> = std::iter::once("team-refused".to_owned())
                    .chain((0..150).map(|i| format!("team-t{i:03}")))
                    .collect();
                return ok(serde_json::json!({
                    "apiVersion": "v1", "kind": "ConfigMap",
                    "metadata": { "name": "catalog-index", "namespace": "catalog-public" },
                    "data": {
                        "teamNamespaces": serde_json::to_string(&teams).unwrap(),
                        "heartbeat": "{}", "resyncSeconds": "600"
                    }
                }));
            }
            let ns = path
                .split('/')
                .skip_while(|p| *p != "namespaces")
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            if ns == "team-refused" {
                let mut r = Response::new(Body::from(
                    serde_json::json!({"kind": "Status", "apiVersion": "v1", "metadata": {},
                        "status": "Failure", "reason": "Forbidden", "code": 403})
                    .to_string(),
                ));
                *r.status_mut() = StatusCode::FORBIDDEN;
                return Ok(r);
            }
            if path.ends_with("/catalogoperations") {
                // The last namespace read holds the oldest critical; every one
                // has an older warning, which still comes after any critical.
                let since = if ns == "team-t098" {
                    "2026-11-29T00:00:00Z"
                } else {
                    "2026-11-30T09:12:00Z"
                };
                return ok(serde_json::json!({
                    "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "CatalogOperationsList",
                    "metadata": {},
                    "items": [{
                        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "CatalogOperations",
                        "metadata": { "name": "component.app", "namespace": ns },
                        "spec": { "target": { "kind": "Component", "namespace": ns, "name": "app" } },
                        "status": {
                            "alerts": [
                                { "source": "am", "name": "HighErrorRate", "severity": "critical", "since": since },
                                { "source": "am", "name": "DiskFilling", "severity": "warning", "since": "2026-11-01T00:00:00Z" },
                                { "source": "am", "name": "JustSaying", "severity": "info", "since": "2026-11-30T09:12:00Z" }
                            ],
                            "alertConditions": [{ "type": "AlertSourceUnreachable", "status": "True",
                                "reason": "Unreachable", "message": "gatus: timeout" }]
                        }
                    }]
                }));
            }
            ok(
                serde_json::json!({ "apiVersion": "v1", "kind": "List", "metadata": {}, "items": [] }),
            )
        }
    });
    kube::Client::new(service, "default")
}

#[tokio::test]
async fn alerts_never_shrink_the_existing_blocks() {
    let seen: Seen = Arc::default();
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), recorder(seen.clone()));
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;
    let blocks = json(portal.get("/api/v1/me/dashboard", Some(&max)).await).await;

    let requests = seen.lock().unwrap().clone();
    let components = requests
        .iter()
        .filter(|p| p.ends_with("/components"))
        .count();
    let operations: Vec<usize> = requests
        .iter()
        .enumerate()
        .filter(|(_, p)| p.ends_with("/catalogoperations"))
        .map(|(i, _)| i)
        .collect();
    let last_component = requests
        .iter()
        .rposition(|p| p.ends_with("/components") || p.ends_with("/catalogbuilds"))
        .unwrap();
    // The projects and builds kept their 200 reads, as without alerts.
    // The refused namespace, then 100 with their builds: the 200 reads of before.
    assert_eq!(components, 101);
    // The alerts come after, on their own 100 reads.
    assert!(operations.iter().all(|i| *i > last_component));
    assert_eq!(operations.len(), 100);
    assert_eq!(blocks["alerts"]["truncated"], true);

    let items = blocks["alerts"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 50, "a home page, not a report");
    assert!(
        items.iter().all(|a| a["alert"]["severity"] == "critical"),
        "info never; a critical before an older warning"
    );
    assert_eq!(items[0]["kind"], "project");
    // Sorted before the cut: the last namespace read leads with its oldest critical.
    assert_eq!(items[0]["team"], "t098");
    assert_eq!(items[1]["team"], "t000");
    assert_eq!(blocks["alerts"]["silent"], serde_json::json!(["gatus"]));
    // A refused list: nothing from there.
    assert!(items.iter().all(|a| a["namespace"] != "team-refused"));
}
