//! T16, alone in its test binary: tracing caches what each call site wants
//! across threads, so a capture must not race other tests.

mod common;

use axum::http::header;
use common::{Logs, TestClients, header_of, portal};
use portal_http::session::SESSION_COOKIE;
use serde_json::json;
use testkit::oidc::FakeIssuer;

/// T16: after refused requests, the logs hold neither the token, nor the
/// cookie, nor the authorization code.
#[tokio::test]
async fn t16_no_token_cookie_or_code_in_the_logs() {
    let logs = Logs::default();
    let _guard = logs.capture();
    let issuer = FakeIssuer::start().await;
    let portal = portal(issuer.clone(), TestClients::default()).await;

    let session = portal.login("dev@example.com", &[]).await;
    let mut che = issuer.claims("dev@example.com", &[]);
    che["azp"] = json!("che-cluster");
    let che = issuer.sign(&che);
    let sealed_che = portal.seal(&che);
    assert_eq!(
        portal.get("/api/v1/me", Some(&sealed_che)).await.status(),
        401
    );
    assert_eq!(
        portal
            .get("/api/v1/me", Some(&format!("{SESSION_COOKIE}={che}")))
            .await
            .status(),
        401
    );
    // The relay has no client for this user: refused after the session.
    assert_eq!(
        portal
            .get("/api/v1/resources", Some(&session))
            .await
            .status(),
        500
    );
    let start = portal.get("/auth/login", None).await;
    let (code, _) = issuer.authorize(
        &header_of(&start, header::LOCATION),
        issuer.claims("dev@example.com", &[]),
    );
    portal
        .get(&format!("/auth/callback?code={code}&state=forged"), None)
        .await;

    let text = logs.text();
    assert!(
        text.contains("session refused"),
        "the refusals are logged: {text}"
    );
    let (_, session_value) = session.split_once('=').unwrap();
    let (_, sealed_value) = sealed_che.split_once('=').unwrap();
    let che_signature = che.rsplit('.').next().unwrap();
    for secret in [
        session_value,
        sealed_value,
        che.as_str(),
        che_signature,
        code.as_str(),
    ] {
        assert!(!text.contains(secret), "a secret reached the logs");
    }
    // Routes are logged by template, never by path or query.
    assert!(
        text.contains("route=/auth/callback") || text.contains("route=\"/auth/callback\""),
        "{text}"
    );
}
