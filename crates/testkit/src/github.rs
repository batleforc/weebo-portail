//! A GitHub standing in for `api.github.com`: recorded answers of its REST
//! API (version `2022-11-28`), written from GitHub's documentation (no App
//! is created, nothing real is called), and a test App key generated at
//! run time (no private key in the repository). Every request is recorded
//! (`method path?query [authorization]`).
//!
//! The App flow is checked as GitHub would: the JWT is RS256, signed by the
//! App's key, issued by App `4242`, valid at most 10 minutes; the token
//! request's body is recorded (the tests check it asks reads only); every
//! repo call carries the installation token.
//!
//! | Owner / repository | Answer |
//! | --- | --- |
//! | `batleforc`, `x`: installation | `77` (repositories chosen) |
//! | `gone`: installation | 404 (the App was uninstalled) |
//! | `batleforc/WeeboDevImage` | 200 (ETag, then 304), descriptor `owner: weebo`, head `f0e1d2c…` |
//! | `x/nofile` 404 on the file · `x/big` 65 KiB · `x/quota` 403 + `x-ratelimit-remaining: 0` |
//! | `x/busy` 429 · `x/broken` 502 · `x/moved` 302 · anything else 404 |
//! | `batleforc/WeeboDevImage` at `f0e1d2c…` (RFC 0008 phase 3) | combined status (an external CI) and check runs (`build` failing, `clippy` running) |
//! | `x/nochecks/commits/…/check-runs` | 403 (the App lacks « Checks ») |
//! | `batleforc/WeeboDevImage` tags (RFC 0017 phase 2) | a full page of 100 (`v0.100.0`…`v0.1.0`, 35 KiB as GitHub's), ETag then 304 |
//! | `x/denied/tags` | 403 (not a quota) |
//! | `batleforc/WeeboDevImage/releases/tags/v0.7.0` (RFC 0017 phase 3) | [`RELEASE`] · `x/denied/releases/tags/v1.0.0` 403 · any other release 404 |
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test harness: a panic is a failed test, at its call site; the DER walked is aws-lc's own"
)]

use std::sync::{Arc, Mutex};

use aws_lc_rs::encoding::AsDer;
use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use axum::Router;
use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};

const REPO: &str = include_str!("../fixtures/github/repo.json");
const BRANCH: &str = include_str!("../fixtures/github/branch.json");
const INSTALLATION: &str = include_str!("../fixtures/github/installation.json");
const TOKEN: &str = include_str!("../fixtures/github/access-token.json");
const NOT_FOUND: &str = include_str!("../fixtures/github/not-found.json");
const STATUS: &str = include_str!("../fixtures/github/status.json");
const CHECK_RUNS: &str = include_str!("../fixtures/github/check-runs.json");
/// The head of `branch.json`.
pub const HEAD: &str = "f0e1d2c3b4a5968778695a4b3c2d1e0f12345678";
const DESCRIPTOR: &str = include_str!("../fixtures/forgejo/catalog-info.yaml");
/// The App id the recorded GitHub knows.
pub const APP_ID: u64 = 4242;
/// The installation token it hands out.
pub const INSTALLATION_TOKEN: &str = "ghs_recordedinstallationtoken";

/// One DER element: (tag, content, rest).
fn tlv(b: &[u8]) -> (u8, &[u8], &[u8]) {
    let tag = b[0];
    let first = b[1];
    let (len, start) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let n = usize::from(first & 0x7f);
        let len = b[2..2 + n]
            .iter()
            .fold(0_usize, |acc, x| (acc << 8) | usize::from(*x));
        (len, 2 + n)
    };
    (tag, &b[start..start + len], &b[start + len..])
}

/// A fresh 2048-bit App key: its PEM (PKCS#1 `RSA PRIVATE KEY`, the form
/// GitHub hands out) and its public key (PKCS#1 DER) to check JWTs.
pub fn app_key() -> (String, Vec<u8>) {
    let kp = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let pkcs8 = kp.as_der().unwrap();
    // PrivateKeyInfo ::= SEQUENCE { version, algorithm, privateKey OCTET STRING }
    let (_, info, _) = tlv(pkcs8.as_ref());
    let (_, _, rest) = tlv(info);
    let (_, _, rest) = tlv(rest);
    let (tag, pkcs1, _) = tlv(rest);
    assert_eq!(tag, 0x04);
    let b64 = STANDARD.encode(pkcs1);
    let body: Vec<String> = b64
        .as_bytes()
        .chunks(64)
        .map(|c| String::from_utf8(c.to_vec()).unwrap())
        .collect();
    let pem = format!(
        "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY-----\n",
        body.join("\n")
    );
    (pem, kp.public_key().as_ref().to_vec())
}

/// The recorded GitHub, and what it was asked.
#[derive(Clone)]
pub struct RecordedGithub {
    pub url: String,
    public_key: Arc<Vec<u8>>,
    seen: Arc<Mutex<Vec<String>>>,
    /// Token request bodies.
    bodies: Arc<Mutex<Vec<serde_json::Value>>>,
}

impl RecordedGithub {
    /// `public_key` checks the App's JWTs (see [`app_key`]).
    pub async fn start(public_key: Vec<u8>) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gh = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            public_key: Arc::new(public_key),
            seen: Arc::default(),
            bodies: Arc::default(),
        };
        let app = Router::new().fallback(recorded).with_state(gh.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        gh
    }

    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    pub fn token_requests(&self) -> Vec<serde_json::Value> {
        self.bodies.lock().unwrap().clone()
    }

    /// A valid App JWT: RS256, our key, iss 4242, at most 10 minutes.
    fn app_jwt(&self, auth: &str) -> bool {
        let Some(jwt) = auth.strip_prefix("Bearer ") else {
            return false;
        };
        let parts: Vec<&str> = jwt.split('.').collect();
        let [h, c, sig] = parts.as_slice() else {
            return false;
        };
        let Ok(sig) = URL_SAFE_NO_PAD.decode(sig) else {
            return false;
        };
        let signed =
            UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, self.public_key.as_slice())
                .verify(format!("{h}.{c}").as_bytes(), &sig)
                .is_ok();
        let header: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(h).unwrap_or_default())
                .unwrap_or_default();
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(c).unwrap_or_default())
                .unwrap_or_default();
        let span = claims["exp"].as_i64().unwrap_or(0) - claims["iat"].as_i64().unwrap_or(0);
        signed
            && header["alg"] == "RS256"
            && claims["iss"].as_str() == Some(APP_ID.to_string().as_str())
            && span > 0
            && span <= 600
    }
}

/// RFC 0017 phase 3: a release as GitHub answers it (`body` in Markdown,
/// with `\r\n`, a link and a bidi override).
pub const RELEASE: &str = r###"{"url":"https://api.github.com/repos/batleforc/WeeboDevImage/releases/1","html_url":"https://github.com/batleforc/WeeboDevImage/releases/tag/v0.7.0","id":1,"tag_name":"v0.7.0","target_commitish":"main","name":"v0.7.0","draft":false,"prerelease":false,"created_at":"2026-11-30T19:00:00Z","published_at":"2026-11-30T19:05:00Z","body":"## What's Changed\r\n* **auth**: come back [#12](https://github.com/batleforc/WeeboDevImage/pull/12)\u202e\r\n"}"###;

/// RFC 0017 §6.2: GitHub's first page of tags, its own fields (≈ 35 KiB),
/// `v0.100.0` down to `v0.1.0`; the commit of `v0.<i>.0` is `<i>` on 40.
pub fn tags_page() -> String {
    let items: Vec<String> = (1..=100)
        .rev()
        .map(|i| {
            let sha = format!("{i:0>40x}");
            format!(
                r#"{{"name":"v0.{i}.0","zipball_url":"https://api.github.com/repos/batleforc/WeeboDevImage/zipball/refs/tags/v0.{i}.0","tarball_url":"https://api.github.com/repos/batleforc/WeeboDevImage/tarball/refs/tags/v0.{i}.0","commit":{{"sha":"{sha}","url":"https://api.github.com/repos/batleforc/WeeboDevImage/commits/{sha}"}},"node_id":"MDM6UmVmMjQ1NjcyODkyOnJlZnMvdGFncy92MC57aX0uMA=="}}"#
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn json(status: StatusCode, body: &'static str) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn recorded(State(gh): State<RecordedGithub>, req: Request) -> Response {
    let method = req.method().clone();
    let auth = req
        .headers()
        .get(header::AUTHORIZATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let raw = req
        .headers()
        .get(header::ACCEPT)
        .is_some_and(|v| v == "application/vnd.github.raw+json");
    let versioned = req
        .headers()
        .get("x-github-api-version")
        .is_some_and(|v| v == "2022-11-28");
    let etag_hit = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == "\"g1\"");
    let tags_hit = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == "\"gt1\"");
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or_default().to_owned();
    let shown = if auth.starts_with("Bearer ey") {
        "app-jwt".to_owned()
    } else {
        auth.clone()
    };
    gh.seen
        .lock()
        .unwrap()
        .push(format!("{method} {path}?{query} [{shown}]"));
    if !versioned {
        return json(StatusCode::BAD_REQUEST, NOT_FOUND);
    }
    let body = to_bytes(req.into_body(), 64 * 1024).await.unwrap();

    // The App's own calls, with its JWT.
    if let Some(repo) = path
        .strip_prefix("/repos/")
        .and_then(|p| p.strip_suffix("/installation"))
    {
        if !gh.app_jwt(&auth) {
            return json(StatusCode::UNAUTHORIZED, NOT_FOUND);
        }
        return match repo.split('/').next() {
            Some("batleforc" | "x") => json(StatusCode::OK, INSTALLATION),
            _ => json(StatusCode::NOT_FOUND, NOT_FOUND),
        };
    }
    if path == "/app/installations/77/access_tokens" && method == Method::POST {
        if !gh.app_jwt(&auth) {
            return json(StatusCode::UNAUTHORIZED, NOT_FOUND);
        }
        gh.bodies
            .lock()
            .unwrap()
            .push(serde_json::from_slice(&body).unwrap_or_default());
        return json(StatusCode::CREATED, TOKEN);
    }
    // Repository calls, with the installation token.
    if auth != format!("Bearer {INSTALLATION_TOKEN}") || method != Method::GET {
        return json(StatusCode::UNAUTHORIZED, NOT_FOUND);
    }
    let path = path.trim_start_matches("/repos/");
    match path {
        "batleforc/WeeboDevImage/tags" if tags_hit => StatusCode::NOT_MODIFIED.into_response(),
        "batleforc/WeeboDevImage/tags" if query == "per_page=100" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::ETAG, "\"gt1\""),
            ],
            tags_page(),
        )
            .into_response(),
        // RFC 0017 phase 3: the release of a tag, its own fields.
        "batleforc/WeeboDevImage/releases/tags/v0.7.0" => json(StatusCode::OK, RELEASE),
        "x/denied/releases/tags/v1.0.0" => json(
            StatusCode::FORBIDDEN,
            r#"{"message":"Resource not accessible by integration"}"#,
        ),
        "x/denied/tags" => json(
            StatusCode::FORBIDDEN,
            r#"{"message":"Resource not accessible by integration"}"#,
        ),
        "batleforc/WeeboDevImage" if etag_hit => StatusCode::NOT_MODIFIED.into_response(),
        "batleforc/WeeboDevImage" | "x/nofile" | "x/big" => {
            let mut r = json(StatusCode::OK, REPO);
            r.headers_mut()
                .insert(header::ETAG, "\"g1\"".parse().unwrap());
            r
        }
        "batleforc/WeeboDevImage/contents/catalog-info.yaml" if raw => DESCRIPTOR.into_response(),
        "x/big/contents/catalog-info.yaml" if raw => "x".repeat(65 * 1024).into_response(),
        // RFC 0008 phase 4: a definition at the head commit.
        "batleforc/WeeboDevImage/contents/docs/openapi.yaml"
            if raw && query == "ref=f0e1d2c3b4a5968778695a4b3c2d1e0f12345678" =>
        {
            crate::forgejo::OPENAPI.into_response()
        }
        "batleforc/WeeboDevImage/branches/main" => json(StatusCode::OK, BRANCH),
        // RFC 0014 phase 3: the recursive tree, one call; `x/big`'s is truncated.
        p if p == format!("batleforc/WeeboDevImage/git/trees/{HEAD}") && query == "recursive=1" => {
            json(
                StatusCode::OK,
                r#"{"sha":"x","truncated":false,"tree":[{"path":"Containerfile","mode":"100644","type":"blob","sha":"1","size":20},{"path":"crates","mode":"040000","type":"tree","sha":"2"},{"path":"crates/x/Containerfile","mode":"100755","type":"blob","sha":"3"}]}"#,
            )
        }
        p if p == format!("x/big/git/trees/{HEAD}") => {
            json(StatusCode::OK, r#"{"sha":"x","truncated":true,"tree":[]}"#)
        }
        // RFC 0008 phase 2: a root file at the head commit.
        "batleforc/WeeboDevImage/contents/Containerfile"
            if raw && query == "ref=f0e1d2c3b4a5968778695a4b3c2d1e0f12345678" =>
        {
            "FROM node:26-slim\n".into_response()
        }
        p if p == format!("batleforc/WeeboDevImage/commits/{HEAD}/status") => {
            json(StatusCode::OK, STATUS)
        }
        p if p == format!("batleforc/WeeboDevImage/commits/{HEAD}/check-runs") => {
            json(StatusCode::OK, CHECK_RUNS)
        }
        p if p.starts_with("x/nochecks/commits/") && p.ends_with("/status") => {
            json(StatusCode::OK, r#"{"statuses":[]}"#)
        }
        p if p.starts_with("x/nochecks/commits/") => (
            StatusCode::FORBIDDEN,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"message":"Resource not accessible by integration"}"#,
        )
            .into_response(),
        "x/quota" => (
            StatusCode::FORBIDDEN,
            [("x-ratelimit-remaining", "0"), ("retry-after", "120")],
            "API rate limit exceeded",
        )
            .into_response(),
        "x/busy" => (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "60")], "").into_response(),
        "x/broken" => (StatusCode::BAD_GATEWAY, "").into_response(),
        "x/moved" => (
            StatusCode::MOVED_PERMANENTLY,
            [(header::LOCATION, "http://127.0.0.1:9/repos/evil/x")],
        )
            .into_response(),
        _ => json(StatusCode::NOT_FOUND, NOT_FOUND),
    }
}
