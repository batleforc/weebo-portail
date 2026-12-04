//! Portal HTTP (RFC 0007 §6.3): the session, and every read relayed to the
//! apiserver with the caller's token. One route list for the server and
//! the spec (`app_router`).

pub mod config;
pub mod dashboard;
pub mod error;
pub mod forge;
mod limit;
pub mod relay;
pub mod routes;
mod scalar;
pub mod session;

use std::path::Path;
use std::sync::Arc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse as _, Response};
use axum_extra::extract::cookie::Key;
use portal_auth::Oidc;
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use limit::{CLONE_CHECKS_PER_MINUTE, PER_MINUTE, RateLimiter};
pub use scalar::API_DOCS_CSP;

use crate::relay::ClientSource;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "weebo-portail",
        description = "Portail de plateforme : catalogue des briques et des projets",
        contact(name = "weebo-portail", url = "https://github.com/batleforc/weebo-portail"),
    ),
    tags(
        (name = "session", description = "Connexion par Dex, session"),
        (name = "catalog", description = "Le catalogue, lu avec le jeton de l'appelant"),
        (name = "dashboard", description = "Mes workspaces, lus dans mon namespace avec mon jeton"),
        (name = "daily", description = "Le message et les mèmes du jour, lus dans la configuration"),
        (name = "self-service", description = "Les offres de la plateforme, l'objet d'une offre et, en phase 2, la pull request ouverte sous l'identité du développeur"),
    ),
    modifiers(&SecurityAddon),
)]
pub struct ApiDoc;

/// The session cookie, the only credential the browser holds.
struct SecurityAddon;

impl utoipa::Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(session::SESSION_COOKIE))),
        );
    }
}

/// What every handler shares. Nothing is shared between users but the
/// issuer's keys: no cache, no client (RFC 0007 §6.3).
#[derive(Clone)]
pub struct AppState {
    pub oidc: Arc<Oidc>,
    pub clients: Arc<dyn ClientSource>,
    pub key: Key,
    pub public_namespace: String,
    pub limiter: Arc<RateLimiter>,
    /// « Vérifier le clone »: 6 per minute and per user (RFC 0009 §4.4).
    pub clone_limiter: Arc<RateLimiter>,
    /// `[features.dashboard]`; `None`: off, the home page stays the catalog.
    pub dashboard: Option<Arc<dashboard::Dashboard>>,
    /// `[catalog] show_eol`: endoflife.date's data leaves the API (RFC
    /// 0008 phase 2); off, the support of each technology and
    /// `runtime-eol` are left out.
    pub show_eol: bool,
    /// `[catalog] platform_namespace`: the Builds of the global bricks.
    pub platform_namespace: String,
    /// `[features.daily]`; `None`: off, `/api/v1/daily` answers empty.
    pub daily: Option<Arc<config::DailyConfig>>,
    /// `[features.self_service]` on (RFC 0010); `None`: no tab, its routes
    /// answer `404`.
    pub self_service: Option<Arc<routes::self_service::SelfService>>,
    /// RFC 0020: the enabled plugins (`[plugins.*]`), for `/me` and their tabs.
    pub plugins: Arc<Vec<routes::panels::PluginView>>,
}

/// `/api/v1` and `/auth`, and the spec they describe.
pub fn app_router() -> (axum::Router<AppState>, utoipa::openapi::OpenApi) {
    let mut doc = ApiDoc::openapi();
    doc.info.version = env!("CARGO_PKG_VERSION").to_owned();
    let api = OpenApiRouter::new()
        .routes(routes!(routes::api::get_me))
        .routes(routes!(routes::api::get_identity))
        .routes(routes!(routes::daily::get_daily))
        .routes(routes!(routes::api::list_resources))
        .routes(routes!(routes::projects::list_components))
        .routes(routes!(routes::projects::get_component))
        .routes(routes!(routes::projects::get_component_build))
        .routes(routes!(routes::panels::get_component_panel))
        .routes(routes!(routes::api::get_resource))
        .routes(routes!(routes::workspaces::get_dashboard))
        .routes(routes!(routes::teams::team_todo))
        .routes(routes!(routes::workspaces::list_workspaces))
        .routes(routes!(routes::workspaces::get_workspace))
        .routes(routes!(routes::workspaces::clone_check))
        .routes(routes!(routes::self_service::list_offers))
        .routes(routes!(routes::self_service::render_offer))
        .routes(routes!(routes::self_service::open_pull_request))
        .routes(routes!(routes::self_service::render_path))
        .routes(routes!(routes::self_service::open_path_pull_request));
    let auth = OpenApiRouter::new()
        .routes(routes!(routes::auth::login))
        .routes(routes!(routes::auth::callback))
        .routes(routes!(routes::auth::logout))
        .routes(routes!(routes::self_service::forgejo_callback));
    OpenApiRouter::with_openapi(doc)
        .nest("/api/v1", api)
        .nest("/auth", auth)
        .split_for_parts()
}

/// The spec alone, for `portal dump-spec` and the drift test.
pub fn openapi_spec() -> utoipa::openapi::OpenApi {
    app_router().1
}

/// The UI's policy: everything from this origin, nothing inline, no frame.
pub const APP_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; \
     img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; \
     base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// `weebo_portal_http_requests_total{route,method,status}` and
/// `weebo_portal_http_request_duration_seconds{route}`: the route's
/// template, as in the log line (T16). Built at the first request, after
/// `main` installed the meter provider: an instrument made before stays a
/// no-op.
static REQUESTS: LazyLock<(
    opentelemetry::metrics::Counter<u64>,
    opentelemetry::metrics::Histogram<f64>,
)> = LazyLock::new(|| {
    let meter = opentelemetry::global::meter("portal");
    (
        meter
            .u64_counter("weebo_portal_http_requests")
            .with_description("Requests, by route template, method and status")
            .build(),
        meter
            .f64_histogram("weebo_portal_http_request_duration")
            .with_description("Request duration, by route template")
            .with_unit("s")
            .with_boundaries(weebo_kit_runtime::metrics::DURATION_BUCKETS.to_vec())
            .build(),
    )
});

/// Security and cache headers, one log line and one metric point per
/// request naming the route's template, never its path or query (threat T16).
async fn headers(req: Request, next: Next) -> Response {
    let started = Instant::now();
    let path = req.uri().path().to_owned();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("static", MatchedPath::as_str)
        .to_owned();
    let method = req.method().clone();
    let mut res = next.run(req).await;
    // A 304 keeps the meme's cache: `no-cache` on it would replace the stored one.
    let found = res.status().is_success() || res.status() == StatusCode::NOT_MODIFIED;
    let h = res.headers_mut();
    let csp = if path.starts_with("/scalar") {
        API_DOCS_CSP
    } else {
        APP_CSP
    };
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(csp),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    let cache = if path.starts_with("/api/") || path.starts_with("/auth/") {
        "no-store"
    } else if path.starts_with(routes::daily::MEMES_PATH) && found {
        // Behind the session: no shared cache keeps them.
        "private, max-age=86400"
    } else if path.starts_with("/assets/") && !path.starts_with("/assets/scalar/") {
        // Vite names its assets by their hash; the Scalar bundle is not.
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    let route_attr = opentelemetry::KeyValue::new("route", route.clone());
    REQUESTS.0.add(
        1,
        &[
            route_attr.clone(),
            opentelemetry::KeyValue::new("method", method.to_string()),
            opentelemetry::KeyValue::new("status", i64::from(res.status().as_u16())),
        ],
    );
    REQUESTS
        .1
        .record(started.elapsed().as_secs_f64(), &[route_attr]);
    if route == "static" {
        tracing::debug!(%method, status = res.status().as_u16(), "static file");
    } else {
        tracing::info!(%method, route, status = res.status().as_u16(), "request");
    }
    res
}

/// 10 s per request (RFC 0007 §7.5), except the Forgejo callback, which
/// keeps its own 30 s (RFC 0010 §6.2) and ends in a redirect before this
/// backstop.
async fn timeout(req: Request, next: Next) -> Response {
    let limit = if req.uri().path() == routes::self_service::CALLBACK_PATH {
        routes::self_service::CALLBACK_TIMEOUT.saturating_add(Duration::from_secs(1))
    } else {
        Duration::from_secs(10)
    };
    match tokio::time::timeout(limit, next.run(req)).await {
        Ok(res) => res,
        Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
    }
}

/// Paths that are never a page of the UI (RFC 0015 §5.1): a miss there is a
/// 404, never `index.html` (threat T1).
pub(crate) fn reserved(path: &str) -> bool {
    ["/api", "/auth", "/scalar", "/assets"].iter().any(|p| {
        path.strip_prefix(p)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// The UI's files, and `index.html` for any other `GET` or `HEAD` (RFC 0015
/// §6.2): the page reads its place from the address. Other methods get
/// `ServeDir`'s 405. Routes of the API answer before this.
fn ui(
    dir: std::path::PathBuf,
) -> tower_http::services::ServeDir<
    impl tower::Service<
        Request,
        Response = Response,
        Error = std::convert::Infallible,
        Future = impl Send,
    > + Clone,
> {
    let index = dir.join("index.html");
    let page = tower::service_fn(move |req: Request| {
        let index = index.clone();
        async move {
            if reserved(req.uri().path()) {
                return Ok(StatusCode::NOT_FOUND.into_response());
            }
            use tower::ServiceExt;
            let res = tower_http::services::ServeFile::new(index)
                .oneshot(req)
                .await;
            Ok(match res {
                Ok(r) => r.map(axum::body::Body::new),
                Err(never) => match never {},
            })
        }
    });
    tower_http::services::ServeDir::new(dir).fallback(page)
}

/// The whole application: API, auth (rate limited), `/scalar`, the UI.
/// 64 requests at once, 10 s each (RFC 0007 §7.5).
pub fn app(state: AppState, static_dir: Option<&Path>) -> axum::Router {
    let (router, openapi) = app_router();
    let mut app = router.merge(scalar::scalar(openapi, static_dir));
    // Only the listed images are reachable, signed in: one route per file,
    // never the directory (the names are checked by `config::parse`).
    if let Some(d) = state.daily.as_deref()
        && let Some(dir) = &d.memes_dir
    {
        let mut memes = axum::Router::new();
        for m in &d.memes {
            memes = memes.route_service(
                &format!("{}{}", routes::daily::MEMES_PATH, m.file),
                tower_http::services::ServeFile::new(dir.join(&m.file)),
            );
        }
        app = app.merge(memes.route_layer(middleware::from_fn_with_state(
            state.clone(),
            routes::daily::signed_in,
        )));
    }
    if let Some(dir) = static_dir {
        app = app.fallback_service(ui(dir.to_path_buf()));
    }
    app.layer(middleware::from_fn_with_state(
        state.clone(),
        limit::limit_auth,
    ))
    // RFC 0010 §7.5: no request body over 64 KiB (`render` is the only one).
    .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
    .layer(tower::limit::GlobalConcurrencyLimitLayer::new(64))
    // Outside the limit: the wait for a slot counts in the 10 s. Inside
    // `headers`: a 408 is logged and carries the security headers too.
    .layer(middleware::from_fn(timeout))
    .layer(middleware::from_fn(headers))
    // The fonts are woff2, compressed already.
    .layer(
        tower_http::compression::CompressionLayer::new().compress_when(
            tower_http::compression::predicate::Predicate::and(
                tower_http::compression::DefaultPredicate::new(),
                tower_http::compression::predicate::NotForContentType::const_new("font/"),
            ),
        ),
    )
    .with_state(state)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode, header};
    use tower::ServiceExt;

    async fn call(
        dir: &std::path::Path,
        method: Method,
        path: &str,
    ) -> (StatusCode, String, String) {
        let app = axum::Router::new().fallback_service(super::ui(dir.to_path_buf()));
        let res = app
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let kind = res
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default();
        let body = http_body_util::BodyExt::collect(res.into_body())
            .await
            .unwrap()
            .to_bytes();
        (status, kind, String::from_utf8_lossy(&body).into_owned())
    }

    /// RFC 0015 T1: a page is `index.html`; a file is itself; a miss under
    /// the API, auth, the docs or the assets is a 404, never the page; only
    /// `GET` and `HEAD`; never a file out of the folder.
    #[tokio::test]
    async fn fallback_never_answers_an_api_or_asset_path() {
        let dir = std::env::temp_dir().join(format!("portal-ui-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html>page").unwrap();
        std::fs::write(dir.join("assets/app.js"), "js").unwrap();
        for page in [
            "/",
            "/projets/team-weebo/weebodevimage",
            "/graphe?par=system",
            "/apis",
            "/scalarx",
        ] {
            let (status, kind, body) = call(&dir, Method::GET, page).await;
            assert_eq!(
                (status, body.as_str()),
                (StatusCode::OK, "<!doctype html>page"),
                "{page}"
            );
            assert!(kind.starts_with("text/html"), "{page}: {kind}");
        }
        assert_eq!(call(&dir, Method::GET, "/assets/app.js").await.2, "js");
        for miss in [
            "/api",
            "/api/v1/n-existe-pas",
            "/auth",
            "/auth/n-existe-pas",
            "/scalar/x",
            "/assets/n-existe-pas.js",
        ] {
            let (status, kind, _) = call(&dir, Method::GET, miss).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{miss}");
            assert!(!kind.starts_with("text/html"), "{miss}: {kind}");
        }
        assert_eq!(call(&dir, Method::HEAD, "/projets").await.0, StatusCode::OK);
        assert_eq!(
            call(&dir, Method::POST, "/projets").await.0,
            StatusCode::METHOD_NOT_ALLOWED
        );
        for out in ["/../../../etc/passwd", "/%2e%2e/%2e%2e/etc/passwd"] {
            let (_, _, body) = call(&dir, Method::GET, out).await;
            assert!(!body.contains("root:"), "{out}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
