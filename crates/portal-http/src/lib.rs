//! Portal HTTP (RFC 0007 §6.3): the session, and every read relayed to the
//! apiserver with the caller's token. One route list for the server and
//! the spec (`app_router`).

pub mod config;
pub mod dashboard;
pub mod error;
mod limit;
pub mod relay;
pub mod routes;
mod scalar;
pub mod session;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{MatchedPath, Request};
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum_extra::extract::cookie::Key;
use portal_auth::Oidc;
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use limit::{CLONE_CHECKS_PER_MINUTE, RateLimiter};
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
}

/// `/api/v1` and `/auth`, and the spec they describe.
pub fn app_router() -> (axum::Router<AppState>, utoipa::openapi::OpenApi) {
    let mut doc = ApiDoc::openapi();
    doc.info.version = env!("CARGO_PKG_VERSION").to_owned();
    let api = OpenApiRouter::new()
        .routes(routes!(routes::api::get_me))
        .routes(routes!(routes::api::list_resources))
        .routes(routes!(routes::projects::list_components))
        .routes(routes!(routes::projects::get_component))
        .routes(routes!(routes::projects::get_component_build))
        .routes(routes!(routes::api::get_resource))
        .routes(routes!(routes::workspaces::get_dashboard))
        .routes(routes!(routes::teams::team_todo))
        .routes(routes!(routes::workspaces::list_workspaces))
        .routes(routes!(routes::workspaces::get_workspace))
        .routes(routes!(routes::workspaces::clone_check));
    let auth = OpenApiRouter::new()
        .routes(routes!(routes::auth::login))
        .routes(routes!(routes::auth::callback))
        .routes(routes!(routes::auth::logout));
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

/// Security and cache headers, and one log line per request naming the
/// route's template, never its path or query (threat T16).
async fn headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("static", MatchedPath::as_str)
        .to_owned();
    let method = req.method().clone();
    let mut res = next.run(req).await;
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
    } else if path.starts_with("/assets/") && !path.starts_with("/assets/scalar/") {
        // Vite names its assets by their hash; the Scalar bundle is not.
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if route == "static" {
        tracing::debug!(%method, status = res.status().as_u16(), "static file");
    } else {
        tracing::info!(%method, route, status = res.status().as_u16(), "request");
    }
    res
}

/// The whole application: API, auth (rate limited), `/scalar`, the UI.
/// 64 requests at once, 10 s each (RFC 0007 §7.5).
pub fn app(state: AppState, static_dir: Option<&Path>) -> axum::Router {
    let (router, openapi) = app_router();
    let mut app = router.merge(scalar::scalar(openapi, static_dir));
    if let Some(dir) = static_dir {
        app = app.fallback_service(tower_http::services::ServeDir::new(dir));
    }
    app.layer(middleware::from_fn_with_state(
        state.clone(),
        limit::limit_auth,
    ))
    .layer(middleware::from_fn(headers))
    .layer(tower_http::timeout::TimeoutLayer::with_status_code(
        axum::http::StatusCode::REQUEST_TIMEOUT,
        Duration::from_secs(10),
    ))
    .layer(tower::limit::GlobalConcurrencyLimitLayer::new(64))
    .with_state(state)
}
