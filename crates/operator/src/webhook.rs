//! The alerts webhook (RFC 0019 §4.4, §5.2, phase 3): `POST
//! /hooks/alerts/{id}` only wakes the next projects pass; its body is never
//! interpreted. Fail closed: a source without a webhook secret, an unknown
//! `id`, a bad signature or bearer get the same `401`. Bounds (threat T4):
//! `Content-Length` required and ≤ 64 KiB, headers ≤ 8 KiB, the body read
//! within 5 s, the headers within 5 s (`serve`), 64 open connections and
//! 16 calls at once, 60 authenticated calls a minute per source,
//! 120 refusals a minute in all, one early pass every 60 s.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::post;
use catalog_domain::limit::RateLimiter;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use ring::hmac;
use tokio::sync::Notify;

pub(super) const MAX_BODY: usize = 64 * 1024;
const MAX_HEADERS: usize = 8 * 1024;
const READ_WITHIN: Duration = Duration::from_secs(5);
const CONNECTIONS: usize = 16;
/// Connections held open at once, idle ones included (threat T4).
const OPEN_CONNECTIONS: usize = 64;
/// A connection never lives longer than this, whatever it sends.
const CONNECTION_LIFETIME: Duration = Duration::from_secs(15);
const ACCEPTED_PER_MINUTE: u32 = 60;
const REFUSED_PER_MINUTE: u32 = 120;
/// One early pass at most per this.
pub(super) const WAKE_EVERY: Duration = Duration::from_secs(60);
/// Grafana's optional timestamp is refused past this (threat T3).
const MAX_SKEW_SECS: i64 = 5 * 60;
const SIGNATURE: &str = "x-grafana-alerting-signature";
const TIMESTAMP: &str = "x-grafana-alerting-timestamp";

/// How a source signs its call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookAuth {
    /// HMAC-SHA256 of the body (Grafana's `X-Grafana-Alerting-Signature`),
    /// or of `timestamp:body` when it sends a timestamp.
    Hmac,
    /// `Authorization: Bearer <secret>` (Alertmanager, Gatus).
    Bearer,
}

/// A source's webhook: its secret, or `None` (every call refused).
pub(super) struct Hook {
    pub(super) auth: HookAuth,
    pub(super) secret: Vec<u8>,
}

pub(super) struct Webhook {
    sources: BTreeMap<String, Option<Hook>>,
    wake: Arc<Notify>,
    last_wake: Mutex<Option<Instant>>,
    accepted: RateLimiter,
    refused: RateLimiter,
    /// A key of this process only: bearers are compared as HMACs, in
    /// constant time (`ring::hmac::verify`).
    compare: hmac::Key,
    total: Counter<u64>,
}

impl Webhook {
    pub(super) fn new(
        sources: BTreeMap<String, Option<Hook>>,
        wake: Arc<Notify>,
    ) -> anyhow::Result<Self> {
        let rng = ring::rand::SystemRandom::new();
        let compare = hmac::Key::generate(hmac::HMAC_SHA256, &rng)
            .map_err(|_| anyhow::anyhow!("webhook: no random key"))?;
        Ok(Self {
            sources,
            wake,
            last_wake: Mutex::new(None),
            accepted: RateLimiter::per_minute(ACCEPTED_PER_MINUTE),
            refused: RateLimiter::per_minute(REFUSED_PER_MINUTE),
            compare,
            total: opentelemetry::global::meter("catalog-operator")
                .u64_counter("weebo_catalog_alert_webhook")
                .with_description("Calls of the alerts webhook, by source and result")
                .build(),
        })
    }

    fn count(&self, source: &str, result: &'static str) {
        self.total.add(
            1,
            &[
                KeyValue::new("source", source.to_owned()),
                KeyValue::new("result", result),
            ],
        );
    }

    /// A refusal: `401`, or `429` past the global budget of refusals. The
    /// source is a configured id or `unknown`, never the raw path (T12).
    fn refuse(&self, source: &str, cause: &'static str, now: Instant) -> StatusCode {
        tracing::warn!(source, cause, "alerts webhook refused");
        if self.refused.allow("all", now) {
            self.count(source, "refused");
            StatusCode::UNAUTHORIZED
        } else {
            self.count(source, "limited");
            StatusCode::TOO_MANY_REQUESTS
        }
    }

    fn bearer_ok(&self, secret: &[u8], headers: &HeaderMap) -> bool {
        let Some(given) = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return false;
        };
        let expected = hmac::sign(&self.compare, secret);
        hmac::verify(&self.compare, given.trim().as_bytes(), expected.as_ref()).is_ok()
    }

    /// Wakes the next pass unless one was woken less than 60 s ago: calls
    /// in between are absorbed.
    fn wake(&self, now: Instant) -> bool {
        let mut last = match self.last_wake.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if last.is_some_and(|t| now.duration_since(t) < WAKE_EVERY) {
            return false;
        }
        *last = Some(now);
        self.wake.notify_one();
        true
    }
}

fn hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) || s.len() > 128 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            s.get(i..i.saturating_add(2))
                .and_then(|b| u8::from_str_radix(b, 16).ok())
        })
        .collect()
}

/// Grafana's signature of `body`, with its optional timestamp checked
/// against `now_secs` (T3).
fn hmac_ok(secret: &[u8], headers: &HeaderMap, body: &[u8], now_secs: i64) -> bool {
    let header = |n: &str| headers.get(n).and_then(|v| v.to_str().ok());
    let Some(sig) = header(SIGNATURE).and_then(hex) else {
        return false;
    };
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    match header(TIMESTAMP) {
        Some(ts) => {
            let fresh = ts
                .trim()
                .parse::<i64>()
                .is_ok_and(|t| now_secs.saturating_sub(t).abs() <= MAX_SKEW_SECS);
            let mut signed =
                Vec::with_capacity(ts.len().saturating_add(1).saturating_add(body.len()));
            signed.extend_from_slice(ts.trim().as_bytes());
            signed.push(b':');
            signed.extend_from_slice(body);
            fresh && hmac::verify(&key, &signed, &sig).is_ok()
        }
        None => hmac::verify(&key, body, &sig).is_ok(),
    }
}

async fn hook(State(w): State<Arc<Webhook>>, Path(id): Path<String>, req: Request) -> StatusCode {
    let now = Instant::now();
    // T12: an unknown id is `unknown`, the same 401, no budget of its own.
    let Some((label, entry)) = w.sources.get_key_value(id.as_str()) else {
        return w.refuse("unknown", "unknown source", now);
    };
    let label = label.as_str();
    let Some(hook) = entry else {
        return w.refuse(label, "no webhook secret", now);
    };
    let headers = req.headers().clone();
    let size: usize = headers
        .iter()
        .map(|(k, v)| k.as_str().len().saturating_add(v.len()))
        .fold(0, usize::saturating_add);
    if size > MAX_HEADERS {
        w.refuse(label, "headers too large", now);
        return StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE;
    }
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    match length {
        None => {
            w.refuse(label, "no content-length", now);
            return StatusCode::LENGTH_REQUIRED;
        }
        Some(n) if n > MAX_BODY => {
            w.refuse(label, "body too large", now);
            return StatusCode::PAYLOAD_TOO_LARGE;
        }
        Some(_) => {}
    }
    // Read for the signature only, then dropped: never interpreted (T2).
    let body =
        match tokio::time::timeout(READ_WITHIN, axum::body::to_bytes(req.into_body(), MAX_BODY))
            .await
        {
            Ok(Ok(b)) => b,
            Ok(Err(_)) => return w.refuse(label, "body unreadable", now),
            Err(_) => {
                w.refuse(label, "body too slow", now);
                return StatusCode::REQUEST_TIMEOUT;
            }
        };
    let ok = match hook.auth {
        HookAuth::Bearer => w.bearer_ok(&hook.secret, &headers),
        HookAuth::Hmac => hmac_ok(
            &hook.secret,
            &headers,
            &body,
            jiff::Timestamp::now().as_second(),
        ),
    };
    drop(body);
    if !ok {
        return w.refuse(label, "bad credentials", now);
    }
    // Spent only after the authentication (T4): refusals never use it.
    if !w.accepted.allow(label, now) {
        w.count(label, "limited");
        return StatusCode::TOO_MANY_REQUESTS;
    }
    w.count(label, "accepted");
    if w.wake(now) {
        tracing::info!(source = label, "alerts webhook: next pass woken");
    }
    StatusCode::NO_CONTENT
}

/// The listener's routes, bounded (16 connections).
pub(super) fn router(w: Arc<Webhook>) -> Router {
    Router::new()
        .route("/hooks/alerts/{id}", post(hook))
        .with_state(w)
        .layer(axum::extract::DefaultBodyLimit::max(MAX_BODY))
        .layer(tower::limit::GlobalConcurrencyLimitLayer::new(CONNECTIONS))
}

/// Serves `router` on `listener` until `stop`: like `axum::serve`, but the
/// request head must arrive within `header_within` (a slow client is cut,
/// threat T4), at most 64 connections are open and none lives past 15 s.
pub(super) async fn serve(
    listener: tokio::net::TcpListener,
    router: Router,
    header_within: Duration,
    stop: impl std::future::Future<Output = ()>,
) {
    let open = Arc::new(tokio::sync::Semaphore::new(OPEN_CONNECTIONS));
    tokio::pin!(stop);
    loop {
        let Ok(permit) = open.clone().acquire_owned().await else {
            return;
        };
        let stream = tokio::select! {
            () = &mut stop => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(error) => {
                    tracing::warn!(%error, "alerts webhook: accept");
                    // EMFILE and the like: no hot loop.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        let service = hyper_util::service::TowerToHyperService::new(router.clone());
        tokio::spawn(async move {
            let _permit = permit;
            let connection = hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(header_within)
                // hyper refuses less than 8 KiB: MAX_HEADERS is that floor.
                .max_buf_size(MAX_HEADERS)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service);
            // Cut, not an error: the client was too slow or kept it open.
            if let Ok(Err(error)) = tokio::time::timeout(CONNECTION_LIFETIME, connection).await {
                tracing::debug!(%error, "alerts webhook: connection");
            }
        });
    }
}

/// The header deadline of the real listener.
pub(super) const HEADER_WITHIN: Duration = READ_WITHIN;

#[cfg(test)]
mod tests;
