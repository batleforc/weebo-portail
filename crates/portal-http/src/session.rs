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

pub fn login_cookie(login: &LoginState) -> Result<Cookie<'static>, ApiError> {
    let value = serde_json::to_string(login).map_err(|_| ApiError::Internal)?;
    let mut cookie = base(LOGIN_COOKIE, value);
    cookie.set_max_age(Duration::seconds(LOGIN_TTL_SECS));
    Ok(cookie)
}

pub fn read_login(jar: &PrivateCookieJar) -> Option<LoginState> {
    jar.get(LOGIN_COOKIE)
        .and_then(|c| serde_json::from_str(c.value()).ok())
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
}
