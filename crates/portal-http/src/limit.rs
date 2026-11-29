//! `/auth/*`: 10 requests per minute and per client (RFC 0007 §7.5).
//! The client is the last `X-Forwarded-For` hop (the one Traefik appends),
//! else the peer address. Bounded: at most `MAX_CLIENTS` windows in memory.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::AppState;

pub const PER_MINUTE: u32 = 10;
const WINDOW: Duration = Duration::from_secs(60);
const MAX_CLIENTS: usize = 10_000;

#[derive(Default)]
pub struct AuthLimiter(Mutex<HashMap<String, (Instant, u32)>>);

impl AuthLimiter {
    /// True when `client` may go on.
    pub fn allow(&self, client: &str, now: Instant) -> bool {
        let mut map = match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if map.len() >= MAX_CLIENTS && !map.contains_key(client) {
            map.retain(|_, (start, _)| now.duration_since(*start) < WINDOW);
            if map.len() >= MAX_CLIENTS {
                return false;
            }
        }
        let entry = map.entry(client.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= WINDOW {
            *entry = (now, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 <= PER_MINUTE
    }
}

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

/// Applied to the whole app, acts on `/auth/login` and `/auth/callback`.
pub async fn limit_auth(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let limited = path == "/auth/login" || path == "/auth/callback";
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
        let limiter = AuthLimiter::default();
        let t0 = Instant::now();
        for _ in 0..PER_MINUTE {
            assert!(limiter.allow("a", t0));
        }
        assert!(!limiter.allow("a", t0));
        assert!(limiter.allow("b", t0));
        assert!(limiter.allow("a", t0 + WINDOW));
    }
}
