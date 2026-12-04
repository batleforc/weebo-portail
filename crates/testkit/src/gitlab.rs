//! A GitLab standing in for `gitlab.com`: recorded answers of its `/api/v4`,
//! written from GitLab's REST documentation (nothing real is called).
//! Every request is recorded (`method path?query [authorization]`).
//!
//! | Project | Answer |
//! | --- | --- |
//! | `batleforc%2Fweebo-test` | 200 (public), descriptor `owner: weebo`, branch `main` |
//! | `batleforc%2Finternal` | 200, `visibility: internal` |
//! | `batleforc%2Fempty` | 200, `default_branch: null` |
//! | `batleforc%2Fweebo-test` tree (RFC 0014 phase 3) | 2 keyset pages; the first's `Link` names another host (T9) |
//! | `batleforc%2Fweebo-test` tags (RFC 0017 phase 2) | `v1.1.0`, `v1.0.0` with their message and release (ETag, then 304) |
//! | `x%2Fbig` tags past 2 MiB · `x%2Fdenied` tags 403 |
//! | `batleforc%2Fweebo-test/releases/v1.1.0` (RFC 0017 phase 3) | a release · `x%2Fdenied` 403 · any other 404 |
//! | `x%2Fquota` 429 + `ratelimit-remaining: 0` · `x%2Fbroken` 502 · `x%2Fmoved` 302 · anything else 404 |
#![expect(
    clippy::unwrap_used,
    reason = "test harness: a panic is a failed test, at its call site"
)]

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

const PROJECT: &str = include_str!("../fixtures/gitlab/project.json");
const BRANCH: &str = include_str!("../fixtures/gitlab/branch.json");
const DESCRIPTOR: &str = include_str!("../fixtures/gitlab/catalog-info.yaml");
const NOT_FOUND: &str = include_str!("../fixtures/gitlab/not-found.json");
/// RFC 0017 phase 2: GitLab's tags carry the commit, message and release.
const TAGS: &str = include_str!("../fixtures/gitlab/tags.json");

#[derive(Clone)]
pub struct RecordedGitlab {
    pub url: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl RecordedGitlab {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gl = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            seen: Arc::default(),
        };
        let app = Router::new().fallback(recorded).with_state(gl.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        gl
    }

    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn json(status: StatusCode, body: &'static str) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn recorded(State(gl): State<RecordedGitlab>, req: Request) -> Response {
    let auth = req
        .headers()
        .get(header::AUTHORIZATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let path = req
        .uri()
        .path()
        .trim_start_matches("/api/v4/projects/")
        .to_owned();
    let query = req.uri().query().unwrap_or_default().to_owned();
    gl.seen
        .lock()
        .unwrap()
        .push(format!("{} {path}?{query} [{auth}]", req.method()));
    let tags_hit = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .is_some_and(|v| v == "\"gt1\"");
    match path.as_str() {
        "batleforc%2Fweebo-test/repository/tags" if tags_hit => {
            StatusCode::NOT_MODIFIED.into_response()
        }
        "batleforc%2Fweebo-test/repository/tags" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::ETAG, "\"gt1\""),
            ],
            TAGS,
        )
            .into_response(),
        "x%2Fbig/repository/tags" => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            format!("[{}]", " ".repeat(2 * 1024 * 1024)),
        )
            .into_response(),
        // RFC 0017 phase 3: GitLab's release says `description`.
        "batleforc%2Fweebo-test/releases/v1.1.0" => json(
            StatusCode::OK,
            r####"{"name":"v1.1.0","tag_name":"v1.1.0","description":"### Added\n- __release__ notes","created_at":"2026-11-30T19:00:00Z"}"####,
        ),
        "x%2Fdenied/releases/v1.0.0" => json(StatusCode::FORBIDDEN, r#"{"message":"403 Forbidden"}"#),
        "x%2Fdenied/repository/tags" => json(StatusCode::FORBIDDEN, r#"{"message":"403 Forbidden"}"#),
        "batleforc%2Fweebo-test" => json(StatusCode::OK, PROJECT),
        "batleforc%2Finternal" => json(
            StatusCode::OK,
            r#"{"visibility":"internal","archived":true,"default_branch":"main","web_url":"https://gitlab.com/batleforc/internal"}"#,
        ),
        "batleforc%2Fempty" => json(
            StatusCode::OK,
            r#"{"visibility":"public","archived":false,"default_branch":null}"#,
        ),
        "batleforc%2Fweebo-test/repository/files/catalog-info.yaml/raw" if query == "ref=main" => {
            DESCRIPTOR.into_response()
        }
        "batleforc%2Fweebo-test/repository/branches/main"
        | "batleforc%2Fweebo-test/repository/branches/release%2F1.0" => {
            json(StatusCode::OK, BRANCH)
        }
        // RFC 0008 phase 2: a root file at the head commit.
        "batleforc%2Fweebo-test/repository/files/.mise.toml/raw"
            if query == "ref=0a1b2c3d4e5f60718293a4b5c6d7e8f901234567" =>
        {
            "[tools]\npython = \"3.12\"\n".into_response()
        }
        // RFC 0014 phase 3: a keyset page whose `Link` points elsewhere:
        // only its token may be taken (T9).
        "batleforc%2Fweebo-test/repository/tree" if !query.contains("page_token") => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/json"),
                (
                    header::LINK,
                    "<https://evil.example/api/v4/projects/1/repository/tree?page_token=t2&per_page=100>; rel=\"next\"",
                ),
            ],
            r#"[{"id":"1","name":"ui","type":"tree","path":"ui","mode":"040000"},{"id":"2","name":"mise.toml","type":"blob","path":"mise.toml","mode":"100644"}]"#,
        )
            .into_response(),
        "batleforc%2Fweebo-test/repository/tree" if query.contains("page_token=t2") => json(
            StatusCode::OK,
            r#"[{"id":"3","name":"package.json","type":"blob","path":"ui/package.json","mode":"100644"}]"#,
        ),
        "batleforc%2Fweebo-test/repository/files/ui%2Fpackage.json/raw"
            if query == "ref=0a1b2c3d4e5f60718293a4b5c6d7e8f901234567" =>
        {
            r#"{"packageManager":"pnpm@10.33.0"}"#.into_response()
        }
        // RFC 0008 phase 4: a definition, its path as one encoded segment.
        "batleforc%2Fweebo-test/repository/files/docs%2Fopenapi.yaml/raw"
            if query == "ref=0a1b2c3d4e5f60718293a4b5c6d7e8f901234567" =>
        {
            crate::forgejo::OPENAPI.into_response()
        }
        // RFC 0008 phase 3: the statuses of the head commit.
        "batleforc%2Fweebo-test/repository/commits/0a1b2c3d4e5f60718293a4b5c6d7e8f901234567/statuses" => {
            json(
                StatusCode::OK,
                include_str!("../fixtures/gitlab/statuses.json"),
            )
        }
        "x%2Fquota" => (
            StatusCode::TOO_MANY_REQUESTS,
            [("ratelimit-remaining", "0"), ("retry-after", "30")],
            "Retry later",
        )
            .into_response(),
        "x%2Fbroken" => (StatusCode::BAD_GATEWAY, "").into_response(),
        "x%2Fmoved" => (
            StatusCode::FOUND,
            [(
                header::LOCATION,
                "http://127.0.0.1:9/api/v4/projects/evil%2Fx",
            )],
        )
            .into_response(),
        _ => json(StatusCode::NOT_FOUND, NOT_FOUND),
    }
}
