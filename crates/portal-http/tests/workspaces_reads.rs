//! RFC 0009 threats T1 and T4, without a cluster: the viewer's client is a
//! recorder that answers like the apiserver and keeps every request the
//! portal sends with it.
//! - T4: the workspace routes send `GET`s only, to the three reads of
//!   phases 1 to 3 (`devworkspaces`, `events`, the `WorkspaceUsage` named
//!   `usage`) and the catalog index (its `longhorn` beat), whatever the
//!   request;
//! - T1: only in the namespace computed from the viewer's token, never one
//!   named by the request; a username that gives no namespace sends nothing;
//! - the dashboard off: `404`, nothing sent.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

mod common;

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, Response};
use common::{TestClients, dashboard, json, portal_with};
use testkit::oidc::FakeIssuer;

type Seen = Arc<Mutex<Vec<(String, String)>>>;

/// A client whose apiserver records `(method, path?query)` and answers one
/// `DevWorkspace`, `mine`, no event, a `WorkspaceUsage` and a fresh index.
fn recorder(seen: Seen) -> kube::Client {
    let service = tower::service_fn(move |req: Request<kube::client::Body>| {
        let seen = seen.clone();
        async move {
            let path = req.uri().path().to_owned();
            seen.lock()
                .unwrap()
                .push((req.method().to_string(), req.uri().to_string()));
            let body = if path.ends_with("/workspaceusages/usage") {
                serde_json::json!({
                    "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "WorkspaceUsage",
                    "metadata": { "name": "usage", "namespace": "dev-ws-max" }, "spec": {},
                    "status": { "volumes": [{ "pvc": "claim-devworkspace", "size": 100,
                                              "percent": 93 }] }
                })
            } else if path.ends_with("/configmaps/catalog-index") {
                let beat = serde_json::json!({ "longhorn": jiff::Timestamp::now() }).to_string();
                serde_json::json!({
                    "apiVersion": "v1", "kind": "ConfigMap",
                    "metadata": { "name": "catalog-index", "namespace": "catalog-public" },
                    "data": { "teamNamespaces": "[]", "heartbeat": beat, "resyncSeconds": "600" }
                })
            } else if path == "/api/v1/namespaces/dev-ws-max/configmaps" {
                // RFC 0016: one copy mounted by the hardening, its metadata only.
                serde_json::json!({
                    "apiVersion": "meta.k8s.io/v1", "kind": "PartialObjectMetadataList",
                    "metadata": {},
                    "items": [{ "apiVersion": "meta.k8s.io/v1", "kind": "PartialObjectMetadata",
                                "metadata": { "name": "registry-npmrc", "namespace": "dev-ws-max" } }]
                })
            } else if path.ends_with("/devworkspaces") {
                serde_json::json!({
                    "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspaceList",
                    "metadata": {},
                    "items": [{ "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspace",
                                "metadata": { "name": "mine", "namespace": "dev-ws-max" },
                                "spec": { "started": false, "template": { "components": [
                                    { "name": "tools", "container": {
                                        "image": "registry.internal:5000/weebo/weebodevimage:1.2@sha256:0123" } }] } },
                                "status": { "phase": "Stopped" } }]
                })
            } else {
                serde_json::json!({ "apiVersion": "v1", "kind": "EventList", "metadata": {}, "items": [] })
            };
            Ok::<_, Infallible>(Response::new(Body::from(body.to_string())))
        }
    });
    kube::Client::new(service, "default")
}

#[tokio::test]
async fn the_workspace_routes_send_gets_in_the_viewers_namespace_only() {
    let seen: Seen = Arc::default();
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), recorder(seen.clone()));
    clients
        .0
        .insert("Max.Other@weebo.internal".into(), recorder(seen.clone()));
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;

    let list = json(portal.get("/api/v1/me/workspaces", Some(&max)).await).await;
    assert_eq!(list["namespace"], "dev-ws-max");
    assert_eq!(list["items"][0]["name"], "mine");
    assert_eq!(list["items"][0]["volume"]["percent"], 93);
    // RFC 0016: the image without tag nor digest (a port is no tag), and the mirror.
    assert_eq!(
        list["items"][0]["image"],
        "registry.internal:5000/weebo/weebodevimage"
    );
    assert_eq!(list["items"][0]["mirror"], true);
    assert_eq!(
        portal
            .get("/api/v1/me/workspaces/mine", Some(&max))
            .await
            .status(),
        200
    );
    // The request cannot name another namespace: there is no such parameter.
    for path in [
        "/api/v1/me/workspaces/theirs?namespace=dev-ws-mobile-test",
        "/api/v1/me/workspaces?namespace=dev-ws-mobile-test",
    ] {
        let status = portal.get(path, Some(&max)).await.status();
        assert!(status == 404 || status == 200, "{path}: {status}");
    }
    for bad in ["..%2Fdev-ws-mobile-test", "Mine", "a%20b"] {
        let res = portal
            .get(&format!("/api/v1/me/workspaces/{bad}"), Some(&max))
            .await;
        assert_eq!(res.status(), 400, "{bad}");
    }

    let requests = seen.lock().unwrap().clone();
    assert!(!requests.is_empty());
    for (method, uri) in &requests {
        assert_eq!(method, "GET", "{uri}");
        let path = uri.split('?').next().unwrap();
        assert!(
            path == "/apis/workspace.devfile.io/v1alpha2/namespaces/dev-ws-max/devworkspaces"
                || path == "/api/v1/namespaces/dev-ws-max/events"
                || path
                    == "/apis/catalog.weebo.io/v1alpha1/namespaces/dev-ws-max/workspaceusages/usage"
                || path == "/api/v1/namespaces/catalog-public/configmaps/catalog-index"
                || path == "/api/v1/namespaces/dev-ws-max/configmaps",
            "{uri}"
        );
        // RFC 0016 T4: one object at most, chosen by the apiserver by labels.
        if path == "/api/v1/namespaces/dev-ws-max/configmaps" {
            assert!(uri.contains("limit=1"), "{uri}");
            assert!(
                uri.contains("labelSelector=hardening.weebo.io%2Fmanaged-by%3Dweebo-si-operator%2Ccontroller.devfile.io%2Fmount-to-devworkspace%3Dtrue"),
                "{uri}"
            );
        }
    }

    // A username that gives no DNS label: an empty block, nothing sent.
    seen.lock().unwrap().clear();
    let other = portal
        .login("Max.Other@weebo.internal", &["weebo_user"])
        .await;
    let list = json(portal.get("/api/v1/me/workspaces", Some(&other)).await).await;
    assert_eq!(list["namespace"], serde_json::Value::Null);
    assert_eq!(list["items"], serde_json::json!([]));
    assert_eq!(list["cheUrl"], "https://cde.dev.weebo.poc");
    assert_eq!(
        portal
            .get("/api/v1/me/workspaces/mine", Some(&other))
            .await
            .status(),
        404
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn off_the_routes_answer_404_and_send_nothing() {
    let seen: Seen = Arc::default();
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), recorder(seen.clone()));
    let portal = portal_with(FakeIssuer::start().await, clients, None).await;
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;
    for path in ["/api/v1/me/workspaces", "/api/v1/me/workspaces/mine"] {
        assert_eq!(portal.get(path, Some(&max)).await.status(), 404, "{path}");
    }
    assert!(seen.lock().unwrap().is_empty());
    let me = json(portal.get("/api/v1/me", Some(&max)).await).await;
    assert_eq!(me["dashboard"], false);
    assert_eq!(
        portal.get("/api/v1/me/workspaces", None).await.status(),
        401
    );
}
