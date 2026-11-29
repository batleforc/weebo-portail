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
    session_cookie,
};

/// Start signing in: redirects to Dex
#[utoipa::path(
    get,
    path = "/login",
    tag = "session",
    responses((status = 303, description = "To the issuer's authorization page"))
)]
pub async fn login(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
) -> Result<Response, ApiError> {
    let (url, login) = state.oidc.begin().map_err(|e| {
        tracing::warn!(reason = %e, "login start");
        ApiError::Internal
    })?;
    let jar = jar.add(login_cookie(&login)?);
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
const MAX_PARAM: usize = 512;

/// Come back from Dex: opens the session
#[utoipa::path(
    get,
    path = "/callback",
    tag = "session",
    params(CallbackQuery),
    responses((status = 303, description = "To the portal, with the session cookie or an error code"))
)]
pub async fn callback(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let login = read_login(&jar);
    let jar = jar.remove(removal(LOGIN_COOKIE));
    if query.error.as_deref() == Some("access_denied") {
        return (jar, Redirect::to("/?login=denied")).into_response();
    }
    let (Some(code), Some(query_state), Some(login)) = (query.code, query.state, login) else {
        tracing::info!("callback without code, state or login cookie");
        return (jar, Redirect::to("/?login=error")).into_response();
    };
    if code.len() > MAX_PARAM || query_state.len() > MAX_PARAM {
        return (jar, Redirect::to("/?login=error")).into_response();
    }
    match state.oidc.finish(&code, &query_state, &login).await {
        Ok(viewer) => {
            let cookie = session_cookie(&viewer, jiff::Timestamp::now().as_second());
            let jar = jar.add(cookie);
            // Encrypted, base64: check what the browser would really store.
            let too_big = jar
                .get(SESSION_COOKIE)
                .is_some_and(|_| encrypted_len(&jar) > MAX_COOKIE_BYTES);
            if too_big {
                tracing::warn!("session token too large for a cookie");
                return (
                    jar.remove(removal(SESSION_COOKIE)),
                    Redirect::to("/?login=error"),
                )
                    .into_response();
            }
            tracing::info!("session opened");
            (jar, Redirect::to("/")).into_response()
        }
        Err(reason) => {
            tracing::info!(%reason, "login refused");
            (jar, Redirect::to("/?login=error")).into_response()
        }
    }
}

/// Length of the encrypted session cookie as it will be sent.
fn encrypted_len(jar: &PrivateCookieJar) -> usize {
    let response = jar.clone().into_response();
    response
        .headers()
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter(|v| {
            v.strip_prefix(SESSION_COOKIE)
                .is_some_and(|rest| rest.starts_with('='))
        })
        .map(str::len)
        .max()
        .unwrap_or(0)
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
