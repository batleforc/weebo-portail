//! An in-memory OIDC issuer standing in for Dex (no Dex in the tests):
//! discovery, JWKS, a token endpoint that checks the client secret, the
//! PKCE verifier and the redirect URI, and one-time codes. Its RSA key is
//! generated at start (never committed). It also forges tokens, for the
//! negative tests (another client's `azp`, a wrong `aud`, an expired one).
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test harness: a panic is a failed test, at its call site"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

pub const CLIENT_ID: &str = "portal";
pub const CLIENT_SECRET: &str = "test-client-secret";
pub const AUDIENCE: &str = "weebo-kube";
const KID: &str = "test-key";

struct Pending {
    claims: Value,
    challenge: String,
    redirect_uri: String,
}

struct Inner {
    url: String,
    key: KeyPair,
    kid: Mutex<String>,
    codes: Mutex<HashMap<String, Pending>>,
}

#[derive(Clone)]
pub struct FakeIssuer(Arc<Inner>);

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl FakeIssuer {
    /// Panics on setup failure: a broken harness fails at the call site.
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let issuer = Self(Arc::new(Inner {
            url,
            key: KeyPair::generate(KeySize::Rsa2048).unwrap(),
            kid: Mutex::new(KID.to_owned()),
            codes: Mutex::new(HashMap::new()),
        }));
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/keys", get(jwks))
            .route("/token", post(token))
            .with_state(issuer.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        issuer
    }

    pub fn url(&self) -> &str {
        &self.0.url
    }

    /// A key rotation as a client sees it: tokens and the JWKS carry a new `kid`.
    pub fn rotate(&self) {
        "rotated-key".clone_into(&mut self.0.kid.lock().unwrap());
    }

    /// The claims Dex would put in a portal token for `email`.
    pub fn claims(&self, email: &str, groups: &[&str]) -> Value {
        json!({
            "iss": self.0.url,
            "sub": email,
            "aud": AUDIENCE,
            "azp": CLIENT_ID,
            "exp": now() + 3600,
            "iat": now(),
            "email": email,
            // Dex sends it with the `profile` scope; here, the e-mail's local part.
            "preferred_username": email.split('@').next().unwrap_or(email),
            "groups": groups,
        })
    }

    /// An RS256 JWT of `claims`, signed by this issuer's key.
    pub fn sign(&self, claims: &Value) -> String {
        let header = b64(
            json!({ "alg": "RS256", "typ": "JWT", "kid": *self.0.kid.lock().unwrap() })
                .to_string()
                .as_bytes(),
        );
        let payload = b64(claims.to_string().as_bytes());
        let input = format!("{header}.{payload}");
        let mut sig = vec![0; self.0.key.public_modulus_len()];
        self.0
            .key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                input.as_bytes(),
                &mut sig,
            )
            .unwrap();
        format!("{input}.{}", b64(&sig))
    }

    /// The user signs in: reads the authorization URL the portal built,
    /// records its PKCE challenge, and returns `(code, state)` for the
    /// callback. The token will carry `claims` plus the URL's nonce.
    pub fn authorize(&self, authorize_url: &str, mut claims: Value) -> (String, String) {
        let url = query_of(authorize_url);
        assert_eq!(url.get("client_id").map(String::as_str), Some(CLIENT_ID));
        assert_eq!(
            url.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert!(
            url.get("scope")
                .is_some_and(|s| s.contains(&format!("audience:server:client_id:{AUDIENCE}"))),
            "the portal must ask for a token the apiserver accepts"
        );
        if let Some(nonce) = url.get("nonce") {
            claims["nonce"] = json!(nonce);
        }
        let mut raw = [0_u8; 16];
        aws_lc_rs::rand::fill(&mut raw).unwrap();
        let code = b64(&raw);
        self.0.codes.lock().unwrap().insert(
            code.clone(),
            Pending {
                claims,
                challenge: url.get("code_challenge").cloned().unwrap_or_default(),
                redirect_uri: url.get("redirect_uri").cloned().unwrap_or_default(),
            },
        );
        (code, url.get("state").cloned().unwrap_or_default())
    }
}

/// The query of a URL, percent-decoded.
fn query_of(url: &str) -> HashMap<String, String> {
    let uri: axum::http::Uri = url.parse().unwrap();
    axum::extract::Query::<HashMap<String, String>>::try_from_uri(&uri)
        .unwrap()
        .0
}

async fn discovery(State(issuer): State<FakeIssuer>) -> Json<Value> {
    let url = issuer.url();
    Json(json!({
        "issuer": url,
        "authorization_endpoint": format!("{url}/auth"),
        "token_endpoint": format!("{url}/token"),
        "jwks_uri": format!("{url}/keys"),
    }))
}

async fn jwks(State(issuer): State<FakeIssuer>) -> Json<Value> {
    let public = issuer.0.key.public_key();
    Json(json!({ "keys": [{
        "kty": "RSA", "alg": "RS256", "use": "sig", "kid": *issuer.0.kid.lock().unwrap(),
        "n": b64(public.modulus().big_endian_without_leading_zero()),
        "e": b64(public.exponent().big_endian_without_leading_zero()),
    }]}))
}

async fn token(
    State(issuer): State<FakeIssuer>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let expected = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}"))
    );
    if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(expected.as_str()) {
        return (StatusCode::UNAUTHORIZED, "invalid_client").into_response();
    }
    if form.get("grant_type").map(String::as_str) != Some("authorization_code") {
        return (StatusCode::BAD_REQUEST, "unsupported_grant_type").into_response();
    }
    // One-time code: a replayed code is refused.
    let Some(pending) = form
        .get("code")
        .and_then(|c| issuer.0.codes.lock().unwrap().remove(c))
    else {
        return (StatusCode::BAD_REQUEST, "invalid_grant").into_response();
    };
    let verifier = form.get("code_verifier").cloned().unwrap_or_default();
    let challenge =
        b64(aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, verifier.as_bytes()).as_ref());
    if challenge != pending.challenge || form.get("redirect_uri") != Some(&pending.redirect_uri) {
        return (StatusCode::BAD_REQUEST, "invalid_grant").into_response();
    }
    Json(json!({ "id_token": issuer.sign(&pending.claims), "token_type": "bearer", "expires_in": 3600 })).into_response()
}
