//! The session cookie (RFC 0007 §6.3, threat T2): `__Host-portal`,
//! encrypted and authenticated (AES-256-GCM, `cookie` private jar),
//! `Secure`, `HttpOnly`, `SameSite=Lax`, `Path=/`, no `Domain`, expiring
//! with the token it holds. The token is verified again at every request.

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use axum_extra::extract::PrivateCookieJar;
use axum_extra::extract::cookie::{Cookie, Key, SameSite};
use cookie::time::Duration;
use portal_auth::{LoginState, Viewer};

use crate::AppState;
use crate::error::ApiError;

pub const SESSION_COOKIE: &str = "__Host-portal";
pub const LOGIN_COOKIE: &str = "__Host-portal-login";
/// Ten minutes to come back from Dex.
const LOGIN_TTL_SECS: i64 = 600;
/// A browser drops a cookie over 4 KiB: refuse it rather than loop.
pub const MAX_COOKIE_BYTES: usize = 4000;

impl FromRef<AppState> for Key {
    fn from_ref(state: &AppState) -> Self {
        state.key.clone()
    }
}

fn base(name: &'static str, value: String) -> Cookie<'static> {
    Cookie::build((name, value))
        .path("/")
        .secure(true)
        .http_only(true)
        .same_site(SameSite::Lax)
        .build()
}

/// The session cookie holding `viewer`'s token, until the token's `exp`.
pub fn session_cookie(viewer: &Viewer, now: i64) -> Cookie<'static> {
    let mut cookie = base(SESSION_COOKIE, viewer.token().expose().to_owned());
    cookie.set_max_age(Duration::seconds(
        viewer.expires_at.saturating_sub(now).max(0),
    ));
    cookie
}

/// The removal of a cookie (same name, path and attributes).
pub fn removal(name: &'static str) -> Cookie<'static> {
    base(name, String::new())
}

/// The login cookie's content: the OIDC state, and the page to come back to
/// (RFC 0015 decision 2), already checked by `safe_return`. A cookie of an
/// older portal, without `next`, still reads.
#[derive(serde::Serialize, serde::Deserialize)]
struct LoginCookie {
    #[serde(flatten)]
    login: LoginState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

pub fn login_cookie(login: LoginState, next: Option<String>) -> Result<Cookie<'static>, ApiError> {
    let value =
        serde_json::to_string(&LoginCookie { login, next }).map_err(|_| ApiError::Internal)?;
    let mut cookie = base(LOGIN_COOKIE, value);
    cookie.set_max_age(Duration::seconds(LOGIN_TTL_SECS));
    Ok(cookie)
}

/// The OIDC state and the page to come back to, if any.
pub fn read_login(jar: &PrivateCookieJar) -> Option<(LoginState, Option<String>)> {
    jar.get(LOGIN_COOKIE)
        .and_then(|c| serde_json::from_str::<LoginCookie>(c.value()).ok())
        .map(|c| (c.login, c.next))
}

/// The signed-in user: the only extractor that yields a token, hence the
/// only way to a Kubernetes client. Every `/api/` route takes it.
impl FromRequestParts<AppState> for Viewer {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let jar = PrivateCookieJar::<Key>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::Unauthenticated)?;
        viewer_of(&jar, state)
    }
}

/// The session of `jar`, for a route that must redirect rather than answer
/// `401` (the Forgejo callback).
pub fn viewer_of(jar: &PrivateCookieJar, state: &AppState) -> Result<Viewer, ApiError> {
    // A cookie that does not decrypt with our key is simply absent.
    let token = jar
        .get(SESSION_COOKIE)
        .map(|c| c.value().to_owned())
        .ok_or(ApiError::Unauthenticated)?;
    state.oidc.session(token).map_err(|reason| {
        tracing::info!(%reason, "session refused");
        ApiError::Unauthenticated
    })
}

/// RFC 0010 §4.2: one Forgejo flow per cookie, `__Host-portal-forge-` and
/// the first 8 characters of its `state`; never the login cookie.
pub const FORGE_COOKIE_PREFIX: &str = "__Host-portal-forge-";
/// Ten minutes to come back from Forgejo.
const FORGE_TTL_SECS: i64 = 600;

/// The flow cookie's name for `state` (base64url: cookie-name safe).
pub fn forge_cookie_name(state: &str) -> Option<String> {
    state
        .get(..8)
        .filter(|p| {
            p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .map(|p| format!("{FORGE_COOKIE_PREFIX}{p}"))
}

/// The flow cookie holding `value` (already JSON), encrypted by the jar.
pub fn forge_cookie(name: String, value: String) -> Cookie<'static> {
    let mut cookie = Cookie::build((name, value))
        .path("/")
        .secure(true)
        .http_only(true)
        .same_site(SameSite::Lax)
        .build();
    cookie.set_max_age(Duration::seconds(FORGE_TTL_SECS));
    cookie
}

/// The removal of the flow cookie `name`.
pub fn forge_removal(name: String) -> Cookie<'static> {
    Cookie::build((name, String::new()))
        .path("/")
        .secure(true)
        .http_only(true)
        .same_site(SameSite::Lax)
        .build()
}

/// Length of the `Set-Cookie` line of `name` as the browser receives it
/// (encrypted, base64), to refuse what it would drop (over 4000 bytes).
pub fn set_cookie_len(jar: &PrivateCookieJar, name: &str) -> usize {
    use axum::response::IntoResponse as _;
    let response = jar.clone().into_response();
    response
        .headers()
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter(|v| {
            v.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('='))
        })
        .map(str::len)
        .max()
        .unwrap_or(0)
}
