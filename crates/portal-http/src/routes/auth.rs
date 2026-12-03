//! `/auth`: sign in through Dex, sign out (RFC 0007 §5.2). Errors end on
//! the portal's home with a code the UI turns into a sentence; the reason
//! is logged, never the code, state or token (threat T16).

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::PrivateCookieJar;
use serde::Deserialize;
use utoipa::IntoParams;

use crate::AppState;
use crate::error::ApiError;
use crate::session::{
    LOGIN_COOKIE, MAX_COOKIE_BYTES, SESSION_COOKIE, login_cookie, read_login, removal,
    session_cookie, set_cookie_len,
};

/// RFC 0007 §10.1 `portal_logins_total{result}`: `success`, `denied` (by
/// the person at Dex), `invalid` (a callback without its code, state or
/// cookie, or a session too large), `refused` (a token that fails its
/// checks) and `error` (Dex did not answer the exchange, §10.2).
static LOGINS: std::sync::LazyLock<opentelemetry::metrics::Counter<u64>> =
    std::sync::LazyLock::new(|| {
        opentelemetry::global::meter("portal")
            .u64_counter("weebo_portal_logins")
            .with_description("Sign-in callbacks, by result")
            .build()
    });

fn count_login(result: &'static str) {
    LOGINS.add(1, &[opentelemetry::KeyValue::new("result", result)]);
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LoginQuery {
    /// RFC 0015 decision 2: the page of the portal to come back to
    /// (`/projets/team-weebo/x`); anything else is ignored.
    pub next: Option<String>,
}

/// Longest `next` kept.
const MAX_NEXT: usize = 512;

/// A page of this portal, or nothing (RFC 0015 T8): a path from the root,
/// never `//` (another host), only `[A-Za-z0-9/._-]`, no `.` or `..`
/// segment, never under `/api`, `/auth`, `/scalar` or `/assets`; a query of
/// `[A-Za-z0-9=&%+._-]`. Whatever passes stays on this origin.
pub fn safe_return(next: &str) -> Option<String> {
    if next.len() > MAX_NEXT {
        return None;
    }
    let (path, query) = next.split_once('?').unwrap_or((next, ""));
    let path_ok = path.starts_with('/')
        && !path.starts_with("//")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        && !path.split('/').any(|s| s == "." || s == "..")
        && !crate::reserved(path);
    let query_ok = query
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"=&%+._-".contains(&b));
    (path_ok && query_ok).then(|| next.to_owned())
}

/// Start signing in: redirects to Dex
#[utoipa::path(
    get,
    path = "/login",
    tag = "session",
    params(LoginQuery),
    responses((status = 303, description = "To the issuer's authorization page"))
)]
pub async fn login(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
    Query(query): Query<LoginQuery>,
) -> Result<Response, ApiError> {
    let (url, login) = state.oidc.begin().map_err(|e| {
        tracing::warn!(reason = %e, "login start");
        ApiError::Internal
    })?;
    let next = query.next.as_deref().and_then(safe_return);
    let jar = jar.add(login_cookie(login, next)?);
    Ok((jar, Redirect::to(url.as_str())).into_response())
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    /// Set by the issuer when it refuses (`access_denied`: not in the
    /// allowed group, RFC 0007 decision O7).
    pub error: Option<String>,
}

/// Longest `code`/`state` accepted from the query.
pub const MAX_PARAM: usize = 512;

/// Come back from Dex: opens the session
#[utoipa::path(
    get,
    path = "/callback",
    tag = "session",
    params(CallbackQuery),
    responses((status = 303, description = "To the page asked at `/login` (or `/`), with the session cookie, or to `/` with an error code"))
)]
pub async fn callback(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let login = read_login(&jar);
    let jar = jar.remove(removal(LOGIN_COOKIE));
    if query.error.as_deref() == Some("access_denied") {
        count_login("denied");
        return (jar, Redirect::to("/?login=denied")).into_response();
    }
    let (Some(code), Some(query_state), Some((login, next))) = (query.code, query.state, login)
    else {
        tracing::info!("callback without code, state or login cookie");
        count_login("invalid");
        return (jar, Redirect::to("/?login=error")).into_response();
    };
    if code.len() > MAX_PARAM || query_state.len() > MAX_PARAM {
        count_login("invalid");
        return (jar, Redirect::to("/?login=error")).into_response();
    }
    match state.oidc.finish(&code, &query_state, &login).await {
        Ok(viewer) => {
            let cookie = session_cookie(&viewer, jiff::Timestamp::now().as_second());
            let jar = jar.add(cookie);
            // Encrypted, base64: check what the browser would really store.
            let too_big = jar
                .get(SESSION_COOKIE)
                .is_some_and(|_| set_cookie_len(&jar, SESSION_COOKIE) > MAX_COOKIE_BYTES);
            if too_big {
                tracing::warn!("session token too large for a cookie");
                count_login("invalid");
                return (
                    jar.remove(removal(SESSION_COOKIE)),
                    Redirect::to("/?login=error"),
                )
                    .into_response();
            }
            tracing::info!("session opened");
            count_login("success");
            // Checked by `safe_return` when it was kept; checked again here.
            let to = next
                .as_deref()
                .and_then(safe_return)
                .unwrap_or_else(|| "/".to_owned());
            (jar, Redirect::to(&to)).into_response()
        }
        Err(reason) => {
            tracing::info!(%reason, "login refused");
            count_login(if matches!(reason, portal_auth::AuthError::Issuer(_)) {
                "error"
            } else {
                "refused"
            });
            (jar, Redirect::to("/?login=error")).into_response()
        }
    }
}

/// Sign out: drops the session cookie
#[utoipa::path(
    post,
    path = "/logout",
    tag = "session",
    responses((status = 204, description = "Signed out")),
    security(("session" = []))
)]
pub async fn logout(jar: PrivateCookieJar) -> impl IntoResponse {
    (jar.remove(removal(SESSION_COOKIE)), StatusCode::NO_CONTENT)
}
