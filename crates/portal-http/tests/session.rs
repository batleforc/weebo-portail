//! The session, without a cluster: §6.P.1 (no cookie, `401`), T2 (the
//! cookie: attributes, tampering, expiry), T3 and §6.P.12 (state, another
//! client's token). T16 is in `logs.rs`, alone in its binary.

mod common;

use axum::http::header;
use common::{TestClients, cookie_pair, header_of, json, portal, set_cookies};
use portal_http::session::SESSION_COOKIE;
use serde_json::json;
use testkit::oidc::{FakeIssuer, now};

/// §6.P.1: `curl -si /api/v1/components` without a cookie → `401`.
#[tokio::test]
async fn without_a_session_the_api_answers_401() {
    let portal = portal(FakeIssuer::start().await, TestClients::default()).await;
    for path in ["/api/v1/resources", "/api/v1/me"] {
        let res = portal.get(path, None).await;
        assert_eq!(res.status(), 401, "{path}");
        assert_eq!(header_of(&res, header::CACHE_CONTROL), "no-store");
        assert!(header_of(&res, header::CONTENT_SECURITY_POLICY).contains("default-src 'self'"));
        assert_eq!(json(res).await, json!({ "error": "unauthenticated" }));
    }
}

/// T2: the cookie is `__Host-`, `Secure`, `HttpOnly`, `SameSite=Lax`,
/// `Path=/`, without `Domain`, and expires with the token.
#[tokio::test]
async fn t2_the_session_cookie_is_locked_down() {
    let issuer = FakeIssuer::start().await;
    let portal = portal(issuer.clone(), TestClients::default()).await;
    let start = portal.get("/auth/login", None).await;
    let login_cookie = cookie_pair(&start, "__Host-portal-login").unwrap();
    let location = header_of(&start, header::LOCATION);
    let (code, state) =
        issuer.authorize(&location, issuer.claims("dev@example.com", &["weebo_user"]));
    let back = portal
        .get(
            &format!("/auth/callback?code={code}&state={state}"),
            Some(&login_cookie),
        )
        .await;
    let line = set_cookies(&back)
        .into_iter()
        .find(|l| l.starts_with("__Host-portal="))
        .unwrap();
    for attr in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/", "Max-Age="] {
        assert!(line.contains(attr), "{attr} missing in {line}");
    }
    assert!(!line.to_lowercase().contains("domain="), "{line}");
    let max_age: i64 = line
        .split("Max-Age=")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        (3500..=3600).contains(&max_age),
        "the cookie lives as long as the token: {max_age}"
    );
    // The login cookie is spent.
    assert!(
        set_cookies(&back)
            .iter()
            .any(|l| l.starts_with("__Host-portal-login=;"))
    );

    let session = cookie_pair(&back, SESSION_COOKIE).unwrap();
    let me = portal.get("/api/v1/me", Some(&session)).await;
    assert_eq!(me.status(), 200);
    assert_eq!(json(me).await["email"], "dev@example.com");

    // Logout removes it.
    let out = portal.post("/auth/logout", Some(&session)).await;
    assert_eq!(out.status(), 204);
    assert!(
        set_cookies(&out)
            .iter()
            .any(|l| l.starts_with("__Host-portal=;") && l.contains("Max-Age=0"))
    );
}

/// T2: a modified cookie, a token pasted in clear, an expired token (even
/// sealed with the right key) → `401`.
#[tokio::test]
async fn t2_tampered_clear_or_expired_cookies_are_refused() {
    let issuer = FakeIssuer::start().await;
    let portal = portal(issuer.clone(), TestClients::default()).await;
    let session = portal.login("dev@example.com", &[]).await;

    let (name, value) = session.split_once('=').unwrap();
    let mut bytes = value.as_bytes().to_vec();
    let mid = bytes.len() / 2;
    bytes[mid] = if bytes[mid] == b'A' { b'B' } else { b'A' };
    let tampered = format!("{name}={}", String::from_utf8(bytes).unwrap());
    assert_eq!(
        portal.get("/api/v1/me", Some(&tampered)).await.status(),
        401
    );

    let token = issuer.sign(&issuer.claims("dev@example.com", &[]));
    assert_eq!(
        portal
            .get("/api/v1/me", Some(&format!("{SESSION_COOKIE}={token}")))
            .await
            .status(),
        401
    );

    let mut expired = issuer.claims("dev@example.com", &[]);
    expired["exp"] = json!(now() - 120);
    assert_eq!(
        portal
            .get("/api/v1/me", Some(&portal.seal(&issuer.sign(&expired))))
            .await
            .status(),
        401
    );
    // Control: the same path with a valid sealed token.
    assert_eq!(
        portal
            .get("/api/v1/me", Some(&portal.seal(&token)))
            .await
            .status(),
        200
    );
}

/// §6.P.12 / T3: a Dex token issued for Che (`azp: che-cluster`) slipped
/// into a session cookie → `401`, even sealed with the portal's key.
#[tokio::test]
async fn t3_a_che_token_in_the_session_cookie_is_refused() {
    let issuer = FakeIssuer::start().await;
    let portal = portal(issuer.clone(), TestClients::default()).await;
    let mut che = issuer.claims("dev@example.com", &[]);
    che["azp"] = json!("che-cluster");
    let che = issuer.sign(&che);
    assert_eq!(
        portal
            .get("/api/v1/me", Some(&portal.seal(&che)))
            .await
            .status(),
        401
    );
    assert_eq!(
        portal
            .get("/api/v1/me", Some(&format!("{SESSION_COOKIE}={che}")))
            .await
            .status(),
        401
    );
}

/// T3: a forged state, a callback without the login cookie, a refusal by
/// Dex: no session is opened, the UI gets an error code.
#[tokio::test]
async fn t3_the_callback_opens_nothing_without_its_state() {
    let issuer = FakeIssuer::start().await;
    let portal = portal(issuer.clone(), TestClients::default()).await;
    let start = portal.get("/auth/login", None).await;
    let login_cookie = cookie_pair(&start, "__Host-portal-login").unwrap();
    let (code, _) = issuer.authorize(
        &header_of(&start, header::LOCATION),
        issuer.claims("dev@example.com", &[]),
    );

    let forged = portal
        .get(
            &format!("/auth/callback?code={code}&state=forged"),
            Some(&login_cookie),
        )
        .await;
    assert_eq!(header_of(&forged, header::LOCATION), "/?login=error");
    assert_eq!(cookie_pair(&forged, SESSION_COOKIE), None);

    let no_cookie = portal
        .get(&format!("/auth/callback?code={code}&state=x"), None)
        .await;
    assert_eq!(header_of(&no_cookie, header::LOCATION), "/?login=error");
    assert_eq!(cookie_pair(&no_cookie, SESSION_COOKIE), None);

    let denied = portal
        .get("/auth/callback?error=access_denied", Some(&login_cookie))
        .await;
    assert_eq!(header_of(&denied, header::LOCATION), "/?login=denied");
}

/// RFC 0007 §7.5: `/auth/*` is limited to 10 per minute per client.
#[tokio::test]
async fn auth_is_rate_limited() {
    let portal = portal(FakeIssuer::start().await, TestClients::default()).await;
    let mut last = 0;
    for _ in 0..11 {
        last = portal.get("/auth/login", None).await.status().as_u16();
    }
    assert_eq!(last, 429);
    // The API is not.
    assert_eq!(portal.get("/api/v1/me", None).await.status(), 401);
}

/// RFC 0015 decision 2: signing in comes back to the page asked; T8: never
/// off the portal, whatever `next` says.
#[tokio::test]
async fn login_never_redirects_off_the_portal() {
    // `/auth` is rate limited: one portal per sign-in.
    async fn back_to(next: &str) -> String {
        let portal = portal(FakeIssuer::start().await, TestClients::default()).await;
        portal
            .login_from(
                &format!("/auth/login?next={next}"),
                "max@weebo.internal",
                &["weebo_user"],
            )
            .await
            .1
    }
    assert_eq!(
        back_to("%2Fprojets%2Fteam-weebo%2Fweebodevimage%2Fbuild").await,
        "/projets/team-weebo/weebodevimage/build"
    );
    assert_eq!(
        back_to("%2Fgraphe%3Fpar%3Dsystem%26vue%3Dtableau").await,
        "/graphe?par=system&vue=tableau"
    );
    for evil in [
        "%2F%2Fevil.example%2Fx",
        "https%3A%2F%2Fevil.example",
        "%2F%5Cevil.example",
        "%2Fapi%2Fv1%2Fme",
        "%2Fauth%2Flogout",
        "%2Fprojets%2F..%2F..%2Fx",
        "javascript%3Aalert(1)",
        "%2Fprojets%0D%0ALocation%3A%20https%3A%2F%2Fevil.example",
    ] {
        assert_eq!(back_to(evil).await, "/", "{evil}");
    }
}
