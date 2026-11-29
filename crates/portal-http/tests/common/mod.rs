//! The portal in-process, against the in-memory issuer (Dex stand-in) and,
//! when a test needs it, envtest. Requests go through the real router.
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    dead_code,
    reason = "integration test helpers: a panic is a failed test; each test file uses a part"
)]

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, header};
use axum::response::IntoResponse;
use axum_extra::extract::PrivateCookieJar;
use axum_extra::extract::cookie::{Cookie, Key};
use http_body_util::BodyExt;
use portal_auth::{Oidc, OidcConfig, Secret, Viewer};
use portal_http::relay::{ClientError, ClientSource};
use portal_http::session::SESSION_COOKIE;
use portal_http::{AppState, AuthLimiter};
use testkit::oidc::{AUDIENCE, CLIENT_ID, CLIENT_SECRET, FakeIssuer};
use tower::ServiceExt;

/// Clients prepared per test user. Envtest has no OIDC: the identity that
/// reaches the apiserver is set by the harness, the portal only picks the
/// client of the signed-in viewer (RFC 0007 §14, « Portail »).
#[derive(Default)]
pub struct TestClients(pub HashMap<String, kube::Client>);

impl ClientSource for TestClients {
    fn client_for(&self, viewer: &Viewer) -> Result<kube::Client, ClientError> {
        self.0
            .get(&viewer.email)
            .cloned()
            .ok_or_else(|| ClientError::Build("no test client for this user".into()))
    }
}

pub struct Portal {
    pub app: Router,
    pub key: Key,
    pub issuer: FakeIssuer,
}

pub async fn portal(issuer: FakeIssuer, clients: TestClients) -> Portal {
    portal_with(issuer, clients, None).await
}

/// `[features.dashboard]` as the chart renders it, `che_url` on `cde.dev.weebo.poc`.
pub fn dashboard() -> portal_http::dashboard::Dashboard {
    let config = portal_http::config::DashboardConfig {
        enabled: true,
        workspace_namespace: "dev-ws-{username}".into(),
        che_url: "https://cde.dev.weebo.poc".into(),
        dormant_after: "30d".into(),
        volume_watch: 0.85,
        log_tail_lines: 200,
    };
    portal_http::dashboard::Dashboard::from_config(Some(&config))
        .unwrap()
        .unwrap()
}

pub async fn portal_with(
    issuer: FakeIssuer,
    clients: TestClients,
    dashboard: Option<portal_http::dashboard::Dashboard>,
) -> Portal {
    let oidc = Oidc::discover(OidcConfig {
        issuer: issuer.url().to_owned(),
        client_id: CLIENT_ID.into(),
        client_secret: Secret::new(CLIENT_SECRET.into()),
        redirect_uri: "https://portal.weebo.poc/auth/callback".into(),
        audience: AUDIENCE.into(),
        ca_pem: None,
    })
    .await
    .unwrap();
    let key = Key::generate();
    let state = AppState {
        oidc: Arc::new(oidc),
        clients: Arc::new(clients),
        key: key.clone(),
        public_namespace: "catalog-public".into(),
        limiter: Arc::new(AuthLimiter::default()),
        dashboard: dashboard.map(Arc::new),
        show_eol: false,
        platform_namespace: "catalog-platform".into(),
    };
    Portal {
        app: portal_http::app(state, None),
        key,
        issuer,
    }
}

impl Portal {
    pub async fn get(&self, path: &str, cookie: Option<&str>) -> Response<Body> {
        let mut req = Request::get(path);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    pub async fn post(&self, path: &str, cookie: Option<&str>) -> Response<Body> {
        let mut req = Request::post(path);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    /// The whole browser flow: `/auth/login`, the issuer, `/auth/callback`.
    /// Returns the session cookie as a `Cookie:` header value.
    pub async fn login(&self, email: &str, groups: &[&str]) -> String {
        let start = self.get("/auth/login", None).await;
        assert_eq!(start.status(), 303);
        let location = header_of(&start, header::LOCATION);
        let login_cookie = cookie_pair(&start, "__Host-portal-login").unwrap();
        let (code, state) = self
            .issuer
            .authorize(&location, self.issuer.claims(email, groups));
        let back = self
            .get(
                &format!("/auth/callback?code={code}&state={state}"),
                Some(&login_cookie),
            )
            .await;
        assert_eq!(back.status(), 303);
        assert_eq!(header_of(&back, header::LOCATION), "/");
        cookie_pair(&back, SESSION_COOKIE).expect("a session cookie")
    }

    /// `token` sealed with the portal's key, as a `Cookie:` header value:
    /// what a stolen key would allow, to test what the portal checks inside.
    pub fn seal(&self, token: &str) -> String {
        let jar = PrivateCookieJar::new(self.key.clone())
            .add(Cookie::new(SESSION_COOKIE, token.to_owned()));
        let res = jar.into_response();
        let set = res
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        set.split(';').next().unwrap().to_owned()
    }
}

pub fn header_of(res: &Response<Body>, name: header::HeaderName) -> String {
    res.headers()
        .get(name)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default()
}

/// Every `Set-Cookie` line.
pub fn set_cookies(res: &Response<Body>) -> Vec<String> {
    res.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .collect()
}

/// `name=value` of the `Set-Cookie` named `name`, unless it is a removal.
pub fn cookie_pair(res: &Response<Body>, name: &str) -> Option<String> {
    set_cookies(res)
        .into_iter()
        .map(|line| line.split(';').next().unwrap().to_owned())
        .find(|pair| {
            pair.split_once('=')
                .is_some_and(|(n, v)| n == name && !v.is_empty())
        })
}

pub async fn json(res: Response<Body>) -> serde_json::Value {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

/// Everything the portal logs while the guard lives (this thread).
#[derive(Clone, Default)]
pub struct Logs(Arc<Mutex<Vec<u8>>>);

impl Logs {
    pub fn capture(&self) -> tracing::subscriber::DefaultGuard {
        let sink = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || sink.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
