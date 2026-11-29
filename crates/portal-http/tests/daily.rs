//! `[features.daily]`: `/api/v1/daily` behind the session, empty when off,
//! and only the listed images served, signed in, cached privately for a
//! day (304 included), never out of `memes_dir`.

mod common;

use axum::body::Body;
use axum::http::{Request, header};
use common::{TestClients, header_of, json, portal, portal_full};
use portal_http::config::{DailyConfig, MemeConfig};
use serde_json::json;
use testkit::oidc::FakeIssuer;
use tower::ServiceExt;

#[tokio::test]
async fn off_the_day_is_empty_and_signed_out_is_401() {
    let portal = portal(FakeIssuer::start().await, TestClients::default()).await;
    assert_eq!(portal.get("/api/v1/daily", None).await.status(), 401);
    let cookie = portal.login("dev@example.com", &["weebo_user"]).await;
    let res = portal.get("/api/v1/daily", Some(&cookie)).await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        json(res).await,
        json!({ "message": null, "messageBy": null, "memes": [] })
    );
}

#[tokio::test]
async fn on_the_day_lists_the_memes_and_serves_only_them() {
    let dir = std::env::temp_dir().join(format!("daily-memes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("chat.png"), b"\x89PNG").unwrap();
    std::fs::write(dir.join("hidden.png"), b"\x89PNG").unwrap();
    let daily = DailyConfig {
        message: Some("Bonjour".into()),
        message_by: Some("Max".into()),
        memes_dir: Some(dir.clone()),
        memes: vec![MemeConfig {
            file: "chat.png".into(),
            alt: "Un chat".into(),
            by: Some("team weebo".into()),
        }],
    };
    let portal = portal_full(
        FakeIssuer::start().await,
        TestClients::default(),
        None,
        Some(daily),
    )
    .await;
    assert_eq!(portal.get("/api/v1/daily", None).await.status(), 401);
    let cookie = portal.login("dev@example.com", &["weebo_user"]).await;
    let res = portal.get("/api/v1/daily", Some(&cookie)).await;
    assert_eq!(res.status(), 200);
    assert_eq!(
        json(res).await,
        json!({ "message": "Bonjour", "messageBy": "Max", "memes": [
            { "src": "/daily/memes/chat.png", "alt": "Un chat", "by": "team weebo" }
        ] })
    );

    let img = portal.get("/daily/memes/chat.png", Some(&cookie)).await;
    assert_eq!(img.status(), 200);
    assert_eq!(header_of(&img, header::CONTENT_TYPE), "image/png");
    assert_eq!(
        header_of(&img, header::CACHE_CONTROL),
        "private, max-age=86400"
    );
    assert_eq!(header_of(&img, header::X_CONTENT_TYPE_OPTIONS), "nosniff");
    // A revalidation keeps the day's cache, and signed out nothing is served.
    let since = header_of(&img, header::LAST_MODIFIED);
    let again = portal
        .app
        .clone()
        .oneshot(
            Request::get("/daily/memes/chat.png")
                .header(header::COOKIE, &cookie)
                .header(header::IF_MODIFIED_SINCE, since)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(again.status(), 304);
    assert_eq!(
        header_of(&again, header::CACHE_CONTROL),
        "private, max-age=86400"
    );
    let out = portal.get("/daily/memes/chat.png", None).await;
    assert_eq!(out.status(), 401);
    assert_eq!(header_of(&out, header::CACHE_CONTROL), "no-cache");
    assert!(header_of(&img, header::CONTENT_SECURITY_POLICY).contains("img-src 'self' data:"));

    // Unlisted, traversal, encoded traversal: not served.
    for path in [
        "/daily/memes/hidden.png",
        "/daily/memes/../hidden.png",
        "/daily/memes/..%2Fhidden.png",
        "/daily/memes/%2e%2e/daily.rs",
        "/daily/memes/",
    ] {
        let res = portal.get(path, Some(&cookie)).await;
        assert_eq!(res.status(), 404, "{path}");
        assert_ne!(
            header_of(&res, header::CACHE_CONTROL),
            "private, max-age=86400"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
