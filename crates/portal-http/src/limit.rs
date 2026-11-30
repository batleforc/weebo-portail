//! Calls per minute and per key, in memory, per replica. `/auth/*`: 10 per
//! client (RFC 0007 §7.5); the client is the last `X-Forwarded-For` hop
//! (the one Traefik appends), else the peer address. « Vérifier le clone »:
//! 6 per user (RFC 0009 §4.4, threat T7). Bounded: at most `MAX_CLIENTS`
//! windows in memory.

use std::net::SocketAddr;
use std::time::Instant;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
pub use catalog_domain::limit::RateLimiter;

use crate::AppState;

pub const PER_MINUTE: u32 = 10;
/// « Vérifier le clone », per user.
pub const CLONE_CHECKS_PER_MINUTE: u32 = 6;

fn client_of(req: &Request) -> String {
    let forwarded = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .map(str::trim)
        .filter(|v| !v.is_empty());
    match forwarded {
        Some(hop) => hop.to_owned(),
        None => req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map_or_else(|| "unknown".to_owned(), |c| c.0.ip().to_string()),
    }
}

/// Applied to the whole app, acts on `/auth/login`, `/auth/callback` and
/// the Forgejo callback (RFC 0010 §4.4).
pub async fn limit_auth(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let limited = path == "/auth/login"
        || path == "/auth/callback"
        || path == crate::routes::self_service::CALLBACK_PATH;
    if !limited || state.limiter.allow(&client_of(&req), Instant::now()) {
        next.run(req).await
    } else {
        StatusCode::TOO_MANY_REQUESTS.into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_per_minute_per_client_then_a_new_window() {
        let limiter = RateLimiter::per_minute(PER_MINUTE);
        let t0 = Instant::now();
        for _ in 0..PER_MINUTE {
            assert!(limiter.allow("a", t0));
        }
        assert!(!limiter.allow("a", t0));
        assert!(limiter.allow("b", t0));
        assert!(limiter.allow("a", t0 + catalog_domain::limit::WINDOW));
        let clone = RateLimiter::per_minute(CLONE_CHECKS_PER_MINUTE);
        for _ in 0..CLONE_CHECKS_PER_MINUTE {
            assert!(clone.allow("max", t0));
        }
        assert!(!clone.allow("max", t0));
    }
}
