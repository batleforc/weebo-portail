//! RFC 0019 §14, threats T1 to T4 and T12 of the webhook.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ring::hmac;
use tokio::sync::Notify;
use tower::ServiceExt;

use super::*;

const SECRET: &[u8] = b"a-shared-secret-of-32-bytes-long";

/// One webhook test at a time: tracing caches a callsite's interest for
/// every thread, and the log test must see its own events.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn webhook() -> (Arc<Webhook>, Arc<Notify>) {
    let wake = Arc::new(Notify::new());
    let sources = BTreeMap::from([
        (
            "am".to_owned(),
            Some(Hook {
                auth: HookAuth::Bearer,
                secret: SECRET.to_vec(),
            }),
        ),
        (
            "grafana".to_owned(),
            Some(Hook {
                auth: HookAuth::Hmac,
                secret: SECRET.to_vec(),
            }),
        ),
        ("gatus".to_owned(), None),
    ]);
    (Arc::new(Webhook::new(sources, wake.clone()).unwrap()), wake)
}

fn call(id: &str, headers: &[(&str, String)], body: &str) -> Request<Body> {
    let mut b = Request::post(format!("/hooks/alerts/{id}"))
        .header("content-length", body.len().to_string());
    for (k, v) in headers {
        b = b.header(*k, v);
    }
    b.body(Body::from(body.to_owned())).unwrap()
}

fn bearer(s: &[u8]) -> Vec<(&'static str, String)> {
    vec![(
        "authorization",
        format!("Bearer {}", String::from_utf8_lossy(s)),
    )]
}

fn signed(body: &str, ts: Option<i64>) -> Vec<(&'static str, String)> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, SECRET);
    let msg = match ts {
        Some(t) => format!("{t}:{body}"),
        None => body.to_owned(),
    };
    let sig: String = hmac::sign(&key, msg.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut h = vec![("x-grafana-alerting-signature", sig)];
    if let Some(t) = ts {
        h.push(("x-grafana-alerting-timestamp", t.to_string()));
    }
    h
}

async fn send(w: &Arc<Webhook>, req: Request<Body>) -> StatusCode {
    router(w.clone()).oneshot(req).await.unwrap().status()
}

async fn woken(wake: &Notify) -> bool {
    tokio::time::timeout(Duration::from_millis(20), wake.notified())
        .await
        .is_ok()
}

/// T1: a source without a webhook secret refuses every call, fail closed.
#[tokio::test]
async fn webhook_without_secret_is_refused() {
    let _serial = SERIAL.lock().await;
    let (w, wake) = webhook();
    assert_eq!(
        send(&w, call("gatus", &bearer(SECRET), "{}")).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(!woken(&wake).await);
}

/// T1: a wrong bearer, a wrong or missing signature: refused, no pass.
#[tokio::test]
async fn webhook_bad_signature_is_refused() {
    let _serial = SERIAL.lock().await;
    let (w, wake) = webhook();
    assert_eq!(
        send(&w, call("am", &bearer(b"wrong-secret-value"), "{}")).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&w, call("am", &[], "{}")).await,
        StatusCode::UNAUTHORIZED
    );
    let mut forged = signed("{}", None);
    forged[0].1 = "00".repeat(32);
    assert_eq!(
        send(&w, call("grafana", &forged, "{}")).await,
        StatusCode::UNAUTHORIZED
    );
    // Signed for another body.
    assert_eq!(
        send(&w, call("grafana", &signed("{}", None), "{\"x\":1}")).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(!woken(&wake).await);
    assert_eq!(
        send(&w, call("am", &bearer(SECRET), "{}")).await,
        StatusCode::NO_CONTENT
    );
    assert!(woken(&wake).await);
}

/// T2: an authenticated call carrying alerts only wakes the pass: the
/// webhook has no way to write anything.
#[tokio::test]
async fn webhook_body_never_becomes_an_alert() {
    let _serial = SERIAL.lock().await;
    let (w, wake) = webhook();
    let body = r#"{"alerts":[{"labels":{"alertname":"Invented","namespace":"team-weebo","service":"x"}}]}"#;
    assert_eq!(
        send(&w, call("grafana", &signed(body, None), body)).await,
        StatusCode::NO_CONTENT
    );
    assert!(woken(&wake).await);
}

/// T3: Grafana's timestamp, signed with the body, older than 5 min.
#[tokio::test]
async fn old_grafana_timestamp_is_refused() {
    let _serial = SERIAL.lock().await;
    let (w, _) = webhook();
    let now = jiff::Timestamp::now().as_second();
    let old = signed("{}", Some(now - 600));
    assert_eq!(
        send(&w, call("grafana", &old, "{}")).await,
        StatusCode::UNAUTHORIZED
    );
    let fresh = signed("{}", Some(now));
    assert_eq!(
        send(&w, call("grafana", &fresh, "{}")).await,
        StatusCode::NO_CONTENT
    );
}

/// T4: three calls in 10 s wake one pass; the next after 60 s wakes again.
#[tokio::test]
async fn webhook_bursts_wake_once() {
    let _serial = SERIAL.lock().await;
    let (w, wake) = webhook();
    for _ in 0..3 {
        assert_eq!(
            send(&w, call("am", &bearer(SECRET), "{}")).await,
            StatusCode::NO_CONTENT
        );
    }
    assert!(woken(&wake).await);
    assert!(!woken(&wake).await, "absorbed");
    let t0 = Instant::now();
    assert!(!w.wake(t0));
    assert!(w.wake(t0 + WAKE_EVERY + Duration::from_secs(1)));
}

/// T4: `Content-Length` required, 64 KiB at most.
#[tokio::test]
async fn oversized_webhook_body_is_refused() {
    let _serial = SERIAL.lock().await;
    let (w, wake) = webhook();
    let big = "x".repeat(MAX_BODY + 1);
    assert_eq!(
        send(&w, call("am", &bearer(SECRET), &big)).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let no_length = Request::post("/hooks/alerts/am")
        .header(
            "authorization",
            format!("Bearer {}", String::from_utf8_lossy(SECRET)),
        )
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(send(&w, no_length).await, StatusCode::LENGTH_REQUIRED);
    let mut fat = bearer(SECRET);
    fat.push(("x-padding", "p".repeat(9000)));
    assert_eq!(
        send(&w, call("am", &fat, "{}")).await,
        StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE
    );
    assert!(!woken(&wake).await);
}

/// T4: refused calls never spend a source's budget of 60 a minute.
#[tokio::test]
async fn refused_calls_do_not_spend_a_source_budget() {
    let _serial = SERIAL.lock().await;
    let (w, _) = webhook();
    for _ in 0..100 {
        send(&w, call("am", &bearer(b"wrong-secret-value"), "{}")).await;
    }
    assert_eq!(
        send(&w, call("am", &bearer(SECRET), "{}")).await,
        StatusCode::NO_CONTENT
    );
    for _ in 0..59 {
        send(&w, call("am", &bearer(SECRET), "{}")).await;
    }
    assert_eq!(
        send(&w, call("am", &bearer(SECRET), "{}")).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

/// T4: a client that never sends its body is cut after 5 s (a real socket).
#[tokio::test]
async fn slow_webhook_is_cut() {
    let _serial = SERIAL.lock().await;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (w, wake) = webhook();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(
        listener,
        router(w),
        HEADER_WITHIN,
        std::future::pending(),
    ));
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST /hooks/alerts/am HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {}\r\ncontent-length: 10\r\n\r\n",
        String::from_utf8_lossy(SECRET)
    );
    s.write_all(head.as_bytes()).await.unwrap();
    let started = Instant::now();
    let mut buf = vec![0; 256];
    let n = tokio::time::timeout(Duration::from_secs(8), s.read(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert!(String::from_utf8_lossy(&buf[..n]).starts_with("HTTP/1.1 408"));
    assert!(started.elapsed() < Duration::from_secs(7));
    assert!(!woken(&wake).await);
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Logs {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// T12: an unknown id gets the same 401, logged and counted as `unknown`,
/// never its raw value.
#[tokio::test(flavor = "current_thread")]
async fn unknown_webhook_id_is_not_logged() {
    let _serial = SERIAL.lock().await;
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    // Other tests' threads may have cached « no interest » for the callsite.
    tracing::callsite::rebuild_interest_cache();
    let (w, wake) = webhook();
    assert_eq!(
        send(&w, call("inconnu", &bearer(SECRET), "{}")).await,
        StatusCode::UNAUTHORIZED
    );
    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(
        text.contains("source=\"unknown\"") || text.contains("source=unknown"),
        "{text}"
    );
    assert!(!text.contains("inconnu"), "{text}");
    assert!(!woken(&wake).await);
}

/// T4 (RFC 0019 §18): a client that never finishes its headers is cut by
/// the header deadline, without waking anything.
#[tokio::test]
async fn slow_headers_are_cut() {
    let _serial = SERIAL.lock().await;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (w, wake) = webhook();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let within = Duration::from_millis(300);
    tokio::spawn(serve(listener, router(w), within, std::future::pending()));
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(b"POST /hooks/alerts/am HTTP/1.1\r\nhost: x\r\n")
        .await
        .unwrap();
    let started = Instant::now();
    let mut buf = vec![0; 256];
    // Cut: the server answers 408 or closes; either way the read ends.
    let read = tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf)).await;
    assert!(read.is_ok(), "the server cut the connection");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(!woken(&wake).await);
}
