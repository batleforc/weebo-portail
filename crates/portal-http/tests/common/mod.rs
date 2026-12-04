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
use portal_http::{AppState, CLONE_CHECKS_PER_MINUTE, RateLimiter};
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
        host_brick: None,
        mirror_brick: None,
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
    portal_full(issuer, clients, dashboard, None).await
}

/// With `[features.daily]` too.
pub async fn portal_full(
    issuer: FakeIssuer,
    clients: TestClients,
    dashboard: Option<portal_http::dashboard::Dashboard>,
    daily: Option<portal_http::config::DailyConfig>,
) -> Portal {
    portal_edit(issuer, clients, |s| {
        s.dashboard = dashboard.map(Arc::new);
        s.daily = daily.map(Arc::new);
    })
    .await
}

/// RFC 0012: « Nouveau projet » over the test offers `repository` and
/// `component`; `ferme`, whose second step is closed; `force`, which sets
/// a path no offer may hold (T1); `absent`, which names no offer.
pub fn paths() -> Vec<catalog_domain::paths::PathSpec> {
    #[derive(serde::Deserialize)]
    struct Paths {
        paths: Vec<catalog_domain::paths::PathSpec>,
    }
    let text = r#"
[[paths]]
id = "nouveau-projet"
title = "Nouveau projet"
fields = [{ id = "name", label = "Nom", type = "dns-label", required = true }]
links = [{ label = "Ouvrir dans Che", url = "https://cde.dev.weebo.poc/#https://git.weebo.poc/{team}/{name}" }]
[[paths.steps]]
offer = "repository"
values = { "metadata.name" = "{name}", "spec.organizationRef.remoteName" = "{team}" }
[[paths.steps]]
offer = "component"
values = { "metadata.name" = "{name}", "spec.locations[0].slug" = "{team}/{name}" }

[[paths]]
id = "ferme"
title = "Fermé"
fields = [{ id = "name", label = "Nom", type = "dns-label", required = true }]
[[paths.steps]]
offer = "component"
values = { "metadata.name" = "{name}", "spec.locations[0].slug" = "{team}/{name}" }
[[paths.steps]]
offer = "org"
values = { "metadata.name" = "{name}" }

[[paths]]
id = "force"
title = "Forcé"
fields = [{ id = "name", label = "Nom", type = "dns-label", required = true }]
[[paths.steps]]
offer = "component"
values = { "metadata.name" = "{name}", "spec.locations[0].slug" = "{team}/{name}", "spec.ownerRef.name" = "{name}" }

[[paths]]
id = "absent"
title = "Absent"
fields = [{ id = "name", label = "Nom", type = "dns-label", required = true }]
[[paths.steps]]
offer = "nope"
values = { "metadata.name" = "{name}" }
"#;
    let paths = toml::from_str::<Paths>(text).unwrap().paths;
    catalog_domain::paths::check_paths(&paths).unwrap();
    paths
}

/// `[features.self_service]` as the chart renders it (`git.weebo.poc`).
pub fn self_service() -> portal_http::routes::self_service::SelfService {
    portal_http::routes::self_service::SelfService::new(
        portal_http::config::SelfServiceConfig {
            enabled: true,
            forge_url: "https://git.weebo.poc".into(),
            team_repo: "{team}/platform".into(),
            branch: "main".into(),
            open_pull_requests: false,
            oauth_client_id_file: None,
            oauth_client_secret_file: None,
            paths: paths(),
        },
        "https://portal.weebo.poc",
    )
    .with_rules(forgejo_org())
}

/// RFC 0020 §6.7: `[plugins.forgejo-org]` on, as the chart renders it with
/// an organization offer.
pub fn forgejo_org() -> Vec<portal_http::routes::self_service::OfferRule> {
    let on = std::collections::BTreeMap::from([(
        "forgejo-org".to_owned(),
        toml::from_str("enabled = true").unwrap(),
    )]);
    portal_http::routes::self_service::offer_rules(&on).unwrap()
}

/// Phase 2 on, against `forge_url` (the fake Forgejo), the OAuth2 client's
/// files in `dir` (written when `credentials`, else absent).
pub fn self_service_phase2(
    forge_url: &str,
    dir: &std::path::Path,
    credentials: bool,
) -> portal_http::routes::self_service::SelfService {
    use testkit::forgejo_oauth::{CLIENT_ID, client_secret};
    std::fs::create_dir_all(dir).unwrap();
    let id = dir.join("FORGEJO_CLIENT_ID");
    let sec = dir.join("FORGEJO_CLIENT_SECRET");
    if credentials {
        std::fs::write(&id, format!("{CLIENT_ID}\n")).unwrap();
        std::fs::write(&sec, client_secret()).unwrap();
    }
    let oauth = portal_auth::ForgejoOAuth::new(portal_auth::ForgejoOAuthConfig {
        forge_url: forge_url.into(),
        redirect_uri: "https://portal.weebo.poc/auth/forgejo/callback".into(),
        client_id_file: id.clone(),
        client_secret_file: sec.clone(),
        ca_pem: None,
    })
    .unwrap();
    portal_http::routes::self_service::SelfService::new(
        portal_http::config::SelfServiceConfig {
            enabled: true,
            forge_url: forge_url.into(),
            team_repo: "{team}/platform".into(),
            branch: "main".into(),
            open_pull_requests: true,
            oauth_client_id_file: Some(id),
            oauth_client_secret_file: Some(sec),
            paths: paths(),
        },
        "https://portal.weebo.poc",
    )
    .with_forge(oauth)
    .with_rules(forgejo_org())
}

/// The portal with every feature off, then `edit` applied to its state.
pub async fn portal_edit(
    issuer: FakeIssuer,
    clients: TestClients,
    edit: impl FnOnce(&mut AppState),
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
    let mut state = AppState {
        oidc: Arc::new(oidc),
        clients: Arc::new(clients),
        key: key.clone(),
        public_namespace: "catalog-public".into(),
        limiter: Arc::new(RateLimiter::per_minute(portal_http::PER_MINUTE)),
        clone_limiter: Arc::new(RateLimiter::per_minute(CLONE_CHECKS_PER_MINUTE)),
        dashboard: None,
        show_eol: false,
        platform_namespace: "catalog-platform".into(),
        daily: None,
        self_service: None,
        plugins: Arc::default(),
    };
    edit(&mut state);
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
        let (cookie, to) = self.login_from("/auth/login", email, groups).await;
        assert_eq!(to, "/");
        cookie
    }

    /// The same flow started at `start` (`/auth/login?next=…`): the session
    /// cookie, and where the callback sends the browser.
    pub async fn login_from(&self, start: &str, email: &str, groups: &[&str]) -> (String, String) {
        let start = self.get(start, None).await;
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
        (
            cookie_pair(&back, SESSION_COOKIE).expect("a session cookie"),
            header_of(&back, header::LOCATION),
        )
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

    /// Everything the whole test binary logs from now on: a thread-local
    /// capture misses callsites a parallel test cached as silent. Once per
    /// binary; the other tests' lines land here too.
    pub fn capture_global(&self) {
        let sink = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || sink.clone())
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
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

/// The clone log reconstructed from RFC 0009 §4.5 and [R7] (§15.2: never
/// observed on the cluster).
pub const CLONE_LOG: &str =
    include_str!("../../../catalog-api/tests/fixtures/clone-volume-full.log");

/// A credential built at run time: no secret-looking literal in the tree.
pub fn secret() -> String {
    ["s3", "cr", "et"].concat()
}

pub type Seen = Arc<Mutex<Vec<(String, String)>>>;

fn reply(status: u16, body: impl Into<axum::body::Bytes>) -> Response<Body> {
    let mut res = Response::new(Body::from(body.into()));
    *res.status_mut() = axum::http::StatusCode::from_u16(status).unwrap();
    res
}

fn pod(name: &str, id: &str, init: &[&str]) -> serde_json::Value {
    let init: Vec<_> = init
        .iter()
        .map(|c| serde_json::json!({ "name": c, "image": "x" }))
        .collect();
    serde_json::json!({
        "metadata": { "name": name, "namespace": "dev-ws-max",
                      "labels": { "controller.devfile.io/devworkspace_id": id } },
        "spec": { "initContainers": init, "containers": [{ "name": "tools", "image": "x" }] }
    })
}

/// An apiserver for `dev-ws-max` that records `(method, path?query)` and
/// answers the clone check, one workspace per case:
/// `cloned` (id `w1`: the full-volume log, an address with a credential and
/// markup; the listing also returns a pod of another workspace), `noclone`
/// (`w2`: no clone container), `gone` (`w3`: no pod), `huge` (`w4`: 10 MiB),
/// `refused` (`w5`: the log is forbidden), `stopped` (no id).
pub fn log_apiserver(seen: Seen) -> kube::Client {
    let service = tower::service_fn(move |req: Request<kube::client::Body>| {
        let seen = seen.clone();
        async move {
            let path = req.uri().path().to_owned();
            let query = req.uri().query().unwrap_or_default().to_owned();
            seen.lock()
                .unwrap()
                .push((req.method().to_string(), req.uri().to_string()));
            let dw = |name: &str, id: Option<&str>| {
                serde_json::json!({ "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspace",
                    "metadata": { "name": name, "namespace": "dev-ws-max" }, "spec": {},
                    "status": { "phase": if id.is_some() { "Running" } else { "Stopped" },
                                "devworkspaceId": id } })
            };
            let res = if path.ends_with("/devworkspaces") {
                let items = [
                    dw("cloned", Some("w1")),
                    dw("noclone", Some("w2")),
                    dw("gone", Some("w3")),
                    dw("huge", Some("w4")),
                    dw("refused", Some("w5")),
                    dw("stopped", None),
                ];
                reply(
                    200,
                    serde_json::json!({ "apiVersion": "workspace.devfile.io/v1alpha2",
                    "kind": "DevWorkspaceList", "metadata": {}, "items": items })
                    .to_string(),
                )
            } else if path == "/api/v1/namespaces/dev-ws-max/pods" {
                let id = query
                    .split('&')
                    .find_map(|p| p.strip_prefix("labelSelector="))
                    .and_then(|s| s.rsplit("%3D").next())
                    .unwrap_or_default()
                    .to_owned();
                let items = match id.as_str() {
                    "w1" => vec![
                        pod("w1-a", "w1", &["project-clone"]),
                        pod("intruder", "w9", &["project-clone"]),
                    ],
                    "w2" => vec![pod("w2-a", "w2", &["other-init"])],
                    "w4" => vec![pod("w4-a", "w4", &["project-clone"])],
                    "w5" => vec![pod("w5-a", "w5", &["project-clone"])],
                    _ => Vec::new(),
                };
                reply(
                    200,
                    serde_json::json!({ "apiVersion": "v1", "kind": "PodList",
                    "metadata": {}, "items": items })
                    .to_string(),
                )
            } else if path.ends_with("/pods/w1-a/log") {
                let s = secret();
                reply(
                    200,
                    format!(
                        "{CLONE_LOG}remote: https://user:{s}@host/repo\n<script>alert(1)</script>\n"
                    ),
                )
            } else if path.ends_with("/pods/w4-a/log") {
                reply(200, "y".repeat(10 * 1024 * 1024))
            } else if path.ends_with("/pods/w5-a/log") {
                reply(
                    403,
                    serde_json::json!({ "kind": "Status", "apiVersion": "v1", "metadata": {},
                    "status": "Failure", "message": "forbidden", "reason": "Forbidden",
                    "code": 403 })
                    .to_string(),
                )
            } else {
                reply(
                    404,
                    serde_json::json!({ "kind": "Status", "apiVersion": "v1", "metadata": {},
                    "status": "Failure", "message": "not found", "reason": "NotFound",
                    "code": 404 })
                    .to_string(),
                )
            };
            Ok::<_, std::convert::Infallible>(res)
        }
    });
    kube::Client::new(service, "default")
}
