//! Alert sources standing in for the real ones (RFC 0019 §14): recorded
//! answers of Alertmanager's `GET /api/v2/alerts` (and Grafana's built-in
//! one at `/api/alertmanager/grafana/api/v2/alerts`), Gatus'
//! `GET /api/v1/endpoints/statuses` and Uptime Kuma's `GET /metrics`,
//! written from their documentation as the RFC read it [R6, R9, R10]; no
//! real source is called. Each request is recorded with its query and
//! whether it carried the expected credential (`TOKEN`, or the API key as a
//! basic password).
//!
//! The first path segment picks a behaviour: `/ok/…` the recorded answer,
//! `/huge/…` 5 MiB, `/slow/…` 30 s, `/fail/…` a 500 whose body names the
//! token, `/notjson/…` HTML.
#![expect(
    clippy::unwrap_used,
    reason = "test harness: a panic is a failed test, at its call site"
)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The bearer token (Alertmanager, Grafana, Gatus) and the Uptime Kuma key.
pub const TOKEN: &str = "s3cr3t-token";

pub const ALERTMANAGER: &str = r#"[
  {"labels": {"alertname": "HighErrorRate", "namespace": "team-weebo", "service": "weebo-portail", "severity": "critical"},
   "annotations": {"summary": "5xx above 5 %"},
   "startsAt": "2026-11-30T09:12:00.000Z", "endsAt": "2026-11-30T10:12:00.000Z",
   "generatorURL": "https://alertmanager.weebo.poc/graph?g0.expr=x",
   "fingerprint": "a1", "receivers": [{"name": "default"}],
   "status": {"state": "active", "silencedBy": [], "inhibitedBy": []}, "updatedAt": "2026-11-30T09:12:00.000Z"},
  {"labels": {"alertname": "PodRestarting", "namespace": "team-weebo", "service": "weebo-portail", "severity": "page"},
   "annotations": {}, "startsAt": "2026-11-30T06:40:00.000Z",
   "generatorURL": "https://ailleurs.example/x",
   "status": {"state": "active"}}
]"#;

pub const GATUS: &str = r#"[
  {"name": "weebo-portail", "group": "team-weebo", "key": "team-weebo_weebo-portail",
   "results": [
     {"status": 200, "success": true, "timestamp": "2026-11-30T09:00:00Z"},
     {"status": 503, "success": false, "timestamp": "2026-11-30T09:57:00Z", "errors": ["HTTP 503"]}
   ]},
  {"name": "api", "group": "team-weebo", "key": "team-weebo_api",
   "results": [{"status": 200, "success": true, "timestamp": "2026-11-30T09:57:00Z"}]},
  {"name": "lonely", "key": "_lonely", "results": []}
]"#;

pub const KUMA: &str = "# HELP monitor_status Monitor Status (1 = UP, 0= DOWN, 2= PENDING, 3= MAINTENANCE)
# TYPE monitor_status gauge
monitor_status{monitor_name=\"team-weebo/weebo-portail\",monitor_type=\"http\",monitor_url=\"https://portal.weebo.poc\",monitor_hostname=\"null\",monitor_port=\"null\"} 0
monitor_status{monitor_name=\"team-weebo/api\",monitor_type=\"http\",monitor_url=\"https://api.weebo.poc\",monitor_hostname=\"null\",monitor_port=\"null\"} 1
monitor_status{monitor_name=\"google\",monitor_type=\"http\",monitor_url=\"https://google.com\",monitor_hostname=\"null\",monitor_port=\"null\"} 0
# HELP monitor_response_time Monitor Response Time (ms)
# TYPE monitor_response_time gauge
monitor_response_time{monitor_name=\"google\"} 42
";

#[derive(Clone)]
pub struct RecordedAlerts {
    pub url: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl RecordedAlerts {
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

    /// `METHOD path?query auth=<yes|no>` per request.
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn authorised(req: &Request) -> bool {
    use base64::Engine as _;
    let basic = base64::engine::general_purpose::STANDARD.encode(format!(":{TOKEN}"));
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == format!("Bearer {TOKEN}") || v == format!("Basic {basic}"))
}

async fn recorded(State(source): State<RecordedAlerts>, req: Request) -> Response {
    let uri = req.uri().clone();
    let auth = authorised(&req);
    source.seen.lock().unwrap().push(format!(
        "{} {} auth={}",
        req.method(),
        uri.path_and_query().map_or("", |p| p.as_str()),
        if auth { "yes" } else { "no" }
    ));
    let path = uri.path();
    let (mode, rest) = path
        .trim_start_matches('/')
        .split_once('/')
        .unwrap_or(("", ""));
    match mode {
        "huge" => return (StatusCode::OK, " ".repeat(5 * 1024 * 1024)).into_response(),
        "slow" => {
            tokio::time::sleep(Duration::from_secs(30)).await;
            return (StatusCode::OK, "[]").into_response();
        }
        "fail" => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("token {TOKEN} at {path}"),
            )
                .into_response();
        }
        "notjson" => return (StatusCode::OK, "<html>maintenance</html>").into_response(),
        _ => {}
    }
    if !auth {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let json = |body: &str| {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            body.to_owned(),
        )
            .into_response()
    };
    match format!("/{rest}").as_str() {
        "/api/v2/alerts" | "/api/alertmanager/grafana/api/v2/alerts" => json(ALERTMANAGER),
        "/api/v1/endpoints/statuses" => json(GATUS),
        "/metrics" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
            KUMA.to_owned(),
        )
            .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}
