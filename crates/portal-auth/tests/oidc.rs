//! The portal's OIDC client against an in-memory issuer (Dex stand-in).
//! Threat T3: replayed code, forged state, wrong nonce, PKCE, another
//! client's token (§6.P.12), wrong audience, expired, foreign key.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use portal_auth::{AuthError, LoginState, Oidc, OidcConfig, Secret};
use serde_json::json;
use testkit::oidc::{AUDIENCE, CLIENT_ID, CLIENT_SECRET, FakeIssuer, now};

async fn oidc(issuer: &FakeIssuer) -> Oidc {
    Oidc::discover(OidcConfig {
        issuer: issuer.url().to_owned(),
        client_id: CLIENT_ID.into(),
        client_secret: Secret::new(CLIENT_SECRET.into()),
        redirect_uri: "https://portal.weebo.poc/auth/callback".into(),
        audience: AUDIENCE.into(),
        ca_pem: None,
    })
    .await
    .unwrap()
}

fn copy(login: &LoginState) -> LoginState {
    LoginState {
        state: login.state.clone(),
        nonce: login.nonce.clone(),
        verifier: login.verifier.clone(),
    }
}

#[tokio::test]
async fn a_full_login_gives_the_viewer_of_the_token() {
    let issuer = FakeIssuer::start().await;
    let oidc = oidc(&issuer).await;
    let (url, login) = oidc.begin().unwrap();
    let (code, state) = issuer.authorize(
        url.as_str(),
        issuer.claims("dev@example.com", &["weebo_user"]),
    );
    let viewer = oidc.finish(&code, &state, &login).await.unwrap();
    assert_eq!(viewer.email, "dev@example.com");
    assert_eq!(viewer.groups, ["weebo_user"]);
    // The session re-verifies the same token.
    assert!(oidc.session(viewer.token().expose().to_owned()).is_ok());
}

#[tokio::test]
async fn a_key_rotated_since_the_last_refresh_is_read_at_login() {
    let issuer = FakeIssuer::start().await;
    let oidc = oidc(&issuer).await;
    issuer.rotate();
    let (url, login) = oidc.begin().unwrap();
    let (code, state) = issuer.authorize(url.as_str(), issuer.claims("dev@example.com", &[]));
    let viewer = oidc.finish(&code, &state, &login).await.unwrap();
    assert_eq!(viewer.email, "dev@example.com");
}

#[tokio::test]
async fn t3_forged_state_replayed_code_wrong_nonce_and_pkce_are_refused() {
    let issuer = FakeIssuer::start().await;
    let oidc = oidc(&issuer).await;

    let (url, login) = oidc.begin().unwrap();
    let (code, _) = issuer.authorize(url.as_str(), issuer.claims("dev@example.com", &[]));
    assert_eq!(
        oidc.finish(&code, "forged", &login).await.err(),
        Some(AuthError::State)
    );
    assert_eq!(
        oidc.finish(&code, "", &login).await.err(),
        Some(AuthError::State)
    );

    // Replay: the code works once.
    let (url, login) = oidc.begin().unwrap();
    let (code, state) = issuer.authorize(url.as_str(), issuer.claims("dev@example.com", &[]));
    oidc.finish(&code, &state, &login).await.unwrap();
    assert!(matches!(
        oidc.finish(&code, &state, &login).await,
        Err(AuthError::Issuer(_))
    ));

    // Another login's nonce (a token injected from a different flow).
    let (url, login) = oidc.begin().unwrap();
    let (code, state) = issuer.authorize(url.as_str(), issuer.claims("dev@example.com", &[]));
    let mut other = copy(&login);
    other.nonce = "another-flow".into();
    assert_eq!(
        oidc.finish(&code, &state, &other).await.err(),
        Some(AuthError::Nonce)
    );

    // PKCE: a stolen code without its verifier.
    let (url, login) = oidc.begin().unwrap();
    let (code, state) = issuer.authorize(url.as_str(), issuer.claims("dev@example.com", &[]));
    let mut stolen = copy(&login);
    stolen.verifier = "not-the-verifier".into();
    assert!(matches!(
        oidc.finish(&code, &state, &stolen).await,
        Err(AuthError::Issuer(_))
    ));
}

/// §6.P.12: a Dex token issued for Che (`azp: che-cluster`), though signed
/// by the right issuer for the right audience, opens no session.
#[tokio::test]
async fn t3_a_token_of_another_client_or_audience_is_refused() {
    let issuer = FakeIssuer::start().await;
    let oidc = oidc(&issuer).await;
    let good = issuer.claims("dev@example.com", &[]);

    let mut che = good.clone();
    che["azp"] = json!("che-cluster");
    assert_eq!(
        oidc.session(issuer.sign(&che)).err(),
        Some(AuthError::WrongClient)
    );
    let mut no_azp = good.clone();
    no_azp.as_object_mut().unwrap().remove("azp");
    assert_eq!(
        oidc.session(issuer.sign(&no_azp)).err(),
        Some(AuthError::WrongClient)
    );

    let mut aud = good.clone();
    aud["aud"] = json!("portal");
    assert_eq!(
        oidc.session(issuer.sign(&aud)).err(),
        Some(AuthError::Invalid)
    );
    let mut iss = good.clone();
    iss["iss"] = json!("https://evil.example");
    assert_eq!(
        oidc.session(issuer.sign(&iss)).err(),
        Some(AuthError::Invalid)
    );
    let mut expired = good.clone();
    expired["exp"] = json!(now() - 3600);
    assert_eq!(
        oidc.session(issuer.sign(&expired)).err(),
        Some(AuthError::Invalid)
    );

    // Same claims, signed by another key (same kid).
    let forger = FakeIssuer::start().await;
    assert_eq!(
        oidc.session(forger.sign(&good)).err(),
        Some(AuthError::Invalid)
    );

    // alg none, garbage, oversized.
    let none = format!("eyJhbGciOiJub25lIn0.{}.", good.to_string().len());
    assert!(oidc.session(none).is_err());
    assert_eq!(
        oidc.session("not-a-jwt".into()).err(),
        Some(AuthError::Malformed)
    );
    assert_eq!(
        oidc.session("a".repeat(9000)).err(),
        Some(AuthError::TooLarge)
    );

    assert!(oidc.session(issuer.sign(&good)).is_ok());
}
