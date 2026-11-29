//! An endoflife.date standing in for the real one (RFC 0008 §6.3): recorded
//! answers of `/api/v1/products/{product}`, written from its API v1 as the
//! RFC read it [R8] (no real source is called). Every request is recorded.
//!
//! | Product | Answer |
//! | --- | --- |
//! | `rust` | 200, schema `1.2.1` (ETag, then 304) |
//! | `nodejs` | 200, schema `1.2.1` |
//! | `python` | 200, schema `2.0.0` |
//! | `go` | 200, 600 KiB |
//! | `ruby` | 200, not JSON |
//! | `php` | 302 to another host |
//! | `down` | 503 |
//! | anything else | 404 |
#![expect(
    clippy::unwrap_used,
    reason = "test harness: a panic is a failed test, at its call site"
)]

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

pub const RUST: &str = include_str!("../../domain/tests/fixtures/eol-rust.json");
pub const NODEJS: &str = include_str!("../../domain/tests/fixtures/eol-nodejs.json");

#[derive(Clone)]
pub struct RecordedEol {
    pub url: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl RecordedEol {
    /// Panics on setup failure: a broken harness fails at the call site.
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let source = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            seen: Arc::default(),
        };
        let app = Router::new().fallback(recorded).with_state(source.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        source
    }

    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn json(body: String) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response()
}

async fn recorded(State(source): State<RecordedEol>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    source.seen.lock().unwrap().push(path.clone());
    let etag_hit = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == "\"e1\"");
    match path.trim_start_matches("/api/v1/products/") {
        "rust" if etag_hit => StatusCode::NOT_MODIFIED.into_response(),
        "rust" => {
            let mut r = json(RUST.to_owned());
            r.headers_mut()
                .insert(header::ETAG, "\"e1\"".parse().unwrap());
            r
        }
        "nodejs" => json(NODEJS.to_owned()),
        "python" => json(NODEJS.replacen("\"1.2.1\"", "\"2.0.0\"", 1)),
        "go" => json(format!("{RUST}{}", " ".repeat(600 * 1024))),
        "ruby" => json("<html>maintenance</html>".to_owned()),
        "php" => (
            StatusCode::FOUND,
            [(header::LOCATION, "http://127.0.0.1:9/api/v1/products/php")],
        )
            .into_response(),
        "down" => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        _ => (StatusCode::NOT_FOUND, "{\"message\":\"not found\"}").into_response(),
    }
}
