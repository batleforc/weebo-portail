//! « Mon compte »: the token's claims next to who the apiserver makes of
//! them, which is what a refused read depends on.

mod common;

use std::collections::HashMap;

use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use common::{TestClients, json, portal};
use serde_json::json;
use testkit::oidc::FakeIssuer;

/// An apiserver that answers the self subject review with `status`, or
/// refuses it.
fn apiserver(status: u16) -> kube::Client {
    let service = tower::service_fn(move |req: Request<kube::client::Body>| async move {
        assert_eq!(req.method(), "POST");
        assert_eq!(
            req.uri().path(),
            "/apis/authentication.k8s.io/v1/selfsubjectreviews"
        );
        let body = json!({
            "apiVersion": "authentication.k8s.io/v1", "kind": "SelfSubjectReview",
            "status": { "userInfo": {
                "username": "labsso:dev@example.com",
                "groups": ["labsso:weebo_moderator", "system:authenticated"],
            } },
        });
        let mut res = Response::new(Body::from(body.to_string()));
        *res.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
        Ok::<_, std::convert::Infallible>(res)
    });
    kube::Client::new(service, "default")
}

async fn identity(status: u16) -> serde_json::Value {
    let clients = TestClients(HashMap::from([(
        "dev@example.com".into(),
        apiserver(status),
    )]));
    let portal = portal(FakeIssuer::start().await, clients).await;
    let session = portal
        .login("dev@example.com", &["weebo_admin", "weebo_moderator"])
        .await;
    let res = portal.get("/api/v1/me/identity", Some(&session)).await;
    assert_eq!(res.status(), 200);
    json(res).await
}

#[tokio::test]
async fn the_token_claims_and_the_apiserver_identity_are_shown_apart() {
    let me = identity(201).await;
    assert_eq!(me["email"], "dev@example.com");
    assert_eq!(me["groups"], json!(["weebo_admin", "weebo_moderator"]));
    assert_eq!(me["cluster"]["username"], "labsso:dev@example.com");
    assert_eq!(
        me["cluster"]["groups"],
        json!(["labsso:weebo_moderator", "system:authenticated"])
    );
}

#[tokio::test]
async fn an_apiserver_that_refuses_leaves_the_cluster_identity_out() {
    let me = identity(403).await;
    assert_eq!(me["email"], "dev@example.com");
    assert!(me["cluster"].is_null());
}

#[tokio::test]
async fn without_a_session_it_answers_401() {
    let portal = portal(FakeIssuer::start().await, TestClients::default()).await;
    assert_eq!(portal.get("/api/v1/me/identity", None).await.status(), 401);
}
