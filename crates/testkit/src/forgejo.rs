//! A Forgejo standing in for `git.weebo.poc`: recorded answers of its
//! `/api/v1`, written from Forgejo's API documentation (no real forge is
//! called). Every request is recorded (`method path?query [authorization]`).
//!
//! | Repository | Answer |
//! | --- | --- |
//! | `batleforc-org/WeeboDevImage` | 200 (ETag, then 304), descriptor `owner: weebo`, branch `main` |
//! | `weebo-si-operator/weebo-forgejo` | 200, descriptor `owner: group:default/mobile` |
//! | `x/nofile` | 200, no descriptor (`404` on the file) |
//! | `x/big` | 200, descriptor of 65 KiB |
//! | `x/private` | 401 · `x/denied` 403 · `x/quota` 403 + `x-ratelimit-remaining: 0` |
//! | `x/busy` | 429 · `x/broken` 502 · `x/moved` 302 · `x/badbranch` `default_branch: ../../admin` |
//! | `batleforc-org/WeeboDevImage` root files (RFC 0008 phase 2) | `mise.lock` (weebo-base's [R1]) and `Containerfile` at commit `a1b2c3…`; the others 404 |
//! | `batleforc-org/WeeboDevImage` statuses (RFC 0008 phase 3) | the combined status at `a1b2c3…`: `build` failing, `clippy`, `audit` |
//! | `batleforc-org/WeeboDevImage` `docs/openapi.yaml` (RFC 0008 phase 4) | an OpenAPI definition at `a1b2c3…` |
//! | `batleforc-org/WeeboDevImage` tree (RFC 0014 phase 3) | 2 pages at `a1b2c3…` (`total_count` 1001): `mise.lock`, `ui/package.json`, a link, a folder |
//! | `x/huge` tree | a page that never ends (`total_count` 10⁶): past 5 pages |
//! | `x/denied/…` | 403 (a statuses read refused) |
//! | `batleforc-org/WeeboDevImage` tags (RFC 0017 phase 2) | [`tags`] of `v0.7.0`…`v0.1.0` and a hostile name (ETag, then 304) |
//! | `batleforc-org/WeeboDevImage/releases/tags/v0.7.0` (RFC 0017 phase 3) | a release · any other 404 |
//! | `x/full` tags | 50 tags (Forgejo's page bound) · `x/big` tags past 2 MiB |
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

const REPO: &str = include_str!("../fixtures/forgejo/repo.json");
const BRANCH: &str = include_str!("../fixtures/forgejo/branch.json");
const DESCRIPTOR: &str = include_str!("../fixtures/forgejo/catalog-info.yaml");
const DESCRIPTOR_MOBILE: &str = include_str!("../fixtures/forgejo/catalog-info-mobile.yaml");
const NOT_FOUND: &str = include_str!("../fixtures/forgejo/not-found.json");
const UNAUTHORIZED: &str = include_str!("../fixtures/forgejo/unauthorized.json");
/// RFC 0008 phase 3: the combined status of [`HEAD`].
pub const STATUSES: &str = include_str!("../fixtures/forgejo/statuses.json");
/// RFC 0008 phase 2: weebo-base's `mise.lock` [R1] and a `Containerfile`.
pub const MISE_LOCK: &str = include_str!("../../domain/tests/fixtures/weebo-base.mise.lock");
pub const CONTAINERFILE: &str = "FROM rust:1.98-slim-bookworm AS build\nFROM rust:latest\n";
/// RFC 0008 phase 4: the definition its descriptor's first `kind: API` names.
pub const OPENAPI: &str = include_str!("../fixtures/openapi.yaml");
const IMAGE_LOWER: &str = "batleforc-org/weebodevimage";
/// RFC 0014 phase 3: one page of a Forgejo tree (its own fields kept).
fn tree_page(page: &str) -> String {
    let items = if page == "page=1" {
        r#"{"path":"mise.lock","mode":"100644","type":"blob","size":10,"sha":"1"},{"path":"Containerfile","mode":"100644","type":"blob","sha":"5"},{"path":"ui","mode":"040000","type":"tree","sha":"2"}"#
    } else {
        r#"{"path":"ui/package.json","mode":"100644","type":"blob","size":10,"sha":"3"},{"path":"package.json","mode":"120000","type":"blob","sha":"4"}"#
    };
    format!(
        r#"{{"sha":"x","url":"u","tree":[{items}],"truncated":true,"page":1,"total_count":1001}}"#
    )
}

/// The head commit of `branch.json`.
pub const HEAD: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

/// RFC 0017 phase 2: a Forgejo list of tags (its own fields), `names` in
/// order, each on the commit `c<i>` padded to 40 hex digits.
pub fn tags(names: &[&str]) -> String {
    let items: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let sha = format!("{i:0>40x}");
            format!(
                r#"{{"name":"{n}","message":"","id":"{sha}","commit":{{"url":"https://git.weebo.poc/api/v1/repos/batleforc-org/WeeboDevImage/git/commits/{sha}","sha":"{sha}","created":"2026-11-30T19:00:00Z"}},"zipball_url":"https://git.weebo.poc/batleforc-org/WeeboDevImage/archive/{n}.zip","tarball_url":"https://git.weebo.poc/batleforc-org/WeeboDevImage/archive/{n}.tar.gz"}}"#
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The tags of `batleforc-org/WeeboDevImage`, newest first.
pub const TAGS: [&str; 8] = [
    "v0.7.0",
    "v0.6.0",
    "v0.5.0",
    "v0.4.0",
    "v0.3.0",
    "%2e%2e%2fother",
    "v0.2.0",
    "v0.1.0",
];

/// The recorded forge, and what it was asked.
#[derive(Clone)]
pub struct RecordedForgejo {
    pub url: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl RecordedForgejo {
    /// Panics on setup failure: a broken harness fails at the call site.
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let forge = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            seen: Arc::default(),
        };
        let app = Router::new().fallback(recorded).with_state(forge.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        forge
    }

    /// Every request so far.
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn json(status: StatusCode, body: &'static str) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn recorded(State(forge): State<RecordedForgejo>, req: Request) -> Response {
    let headers = req.headers();
    let auth = headers
        .get(header::AUTHORIZATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let path = req
        .uri()
        .path()
        .trim_start_matches("/api/v1/repos/")
        .to_owned();
    // Forgejo matches owner and repository whatever their case (a clone
    // URL is read in lower case, RFC 0007 §4.2).
    let path = match path.get(..IMAGE_LOWER.len()) {
        Some(p) if p.eq_ignore_ascii_case(IMAGE_LOWER) => {
            format!(
                "batleforc-org/WeeboDevImage{}",
                path.get(IMAGE_LOWER.len()..).unwrap_or_default()
            )
        }
        _ => path,
    };
    let query = req.uri().query().unwrap_or_default().to_owned();
    forge
        .seen
        .lock()
        .unwrap()
        .push(format!("{} {path}?{query} [{auth}]", req.method()));
    let etag_hit = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == "\"r1\"");
    let tags_hit = headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == "\"t1\"");
    match path.as_str() {
        "batleforc-org/WeeboDevImage/tags" if tags_hit => StatusCode::NOT_MODIFIED.into_response(),
        "batleforc-org/WeeboDevImage/tags" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::ETAG, "\"t1\""),
            ],
            tags(&TAGS),
        )
            .into_response(),
        "x/full/tags" => {
            let names: Vec<String> = (0..50).rev().map(|i| format!("v1.{i}.0")).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                tags(&names),
            )
                .into_response()
        }
        "x/big/tags" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            format!("[{}]", " ".repeat(2 * 1024 * 1024)),
        )
            .into_response(),
        "batleforc-org/WeeboDevImage" if etag_hit => StatusCode::NOT_MODIFIED.into_response(),
        "batleforc-org/WeeboDevImage"
        | "weebo-si-operator/weebo-forgejo"
        | "x/nofile"
        | "x/big" => {
            let mut r = json(StatusCode::OK, REPO);
            r.headers_mut()
                .insert(header::ETAG, "\"r1\"".parse().unwrap());
            r
        }
        "batleforc-org/WeeboDevImage/raw/catalog-info.yaml" => DESCRIPTOR.into_response(),
        "weebo-si-operator/weebo-forgejo/raw/catalog-info.yaml" => {
            DESCRIPTOR_MOBILE.into_response()
        }
        "batleforc-org/WeeboDevImage/branches/main"
        | "weebo-si-operator/weebo-forgejo/branches/main" => json(StatusCode::OK, BRANCH),
        "x/big/raw/catalog-info.yaml" => "x".repeat(65 * 1024).into_response(),
        "batleforc-org/WeeboDevImage/raw/mise.lock" if query == format!("ref={HEAD}") => {
            MISE_LOCK.into_response()
        }
        "batleforc-org/WeeboDevImage/raw/Containerfile" if query == format!("ref={HEAD}") => {
            CONTAINERFILE.into_response()
        }
        "batleforc-org/WeeboDevImage/raw/docs/openapi.yaml" if query == format!("ref={HEAD}") => {
            OPENAPI.into_response()
        }
        p if p == format!("batleforc-org/WeeboDevImage/commits/{HEAD}/status") => {
            json(StatusCode::OK, STATUSES)
        }
        p if p == format!("batleforc-org/WeeboDevImage/git/trees/{HEAD}") => {
            let page = query
                .split('&')
                .find(|q| q.starts_with("page="))
                .unwrap_or("");
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                tree_page(page),
            )
                .into_response()
        }
        p if p.starts_with("x/huge/git/trees/") => json(
            StatusCode::OK,
            r#"{"tree":[{"path":"a","mode":"100644","type":"blob"}],"total_count":1000000}"#,
        ),
        // RFC 0017 phase 3: Forgejo's release of a tag.
        "batleforc-org/WeeboDevImage/releases/tags/v0.7.0" => json(
            StatusCode::OK,
            r#"{"id":7,"tag_name":"v0.7.0","target_commitish":"main","name":"v0.7.0","body":"- (**ui**) a [graph](https://git.weebo.poc/x) that scales","draft":false,"prerelease":false}"#,
        ),
        p if p.starts_with("x/denied/") => json(StatusCode::FORBIDDEN, UNAUTHORIZED),
        "x/private" => json(StatusCode::UNAUTHORIZED, UNAUTHORIZED),
        "x/quota" => (
            StatusCode::FORBIDDEN,
            [("x-ratelimit-remaining", "0"), ("retry-after", "120")],
            "rate limited",
        )
            .into_response(),
        "x/denied" => json(StatusCode::FORBIDDEN, UNAUTHORIZED),
        "x/busy" => (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "60")], "").into_response(),
        "x/broken" => (StatusCode::BAD_GATEWAY, "").into_response(),
        "x/moved" => (
            StatusCode::FOUND,
            [(header::LOCATION, "http://127.0.0.1:9/api/v1/repos/evil/x")],
        )
            .into_response(),
        "x/badbranch" => json(
            StatusCode::OK,
            r#"{"private":false,"archived":false,"default_branch":"../../admin"}"#,
        ),
        _ => json(StatusCode::NOT_FOUND, NOT_FOUND),
    }
}
