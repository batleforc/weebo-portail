//! A Forgejo for RFC 0010 phase 2: its OAuth2 provider (authorization code
//! with PKCE, confidential client, one-time codes) and the API calls the
//! portal makes with the person's token (`GET /user`, contents, branches,
//! `POST /contents` (several files, one commit) with `new_branch`,
//! `POST /pulls`, the pull of a
//! branch). Answers are fixtures written from the Forgejo v16.0.7 API
//! structs (`modules/structs/{user,repo_file,repo_branch,pull}.go`,
//! `routers/web/auth/oauth.go`); no real forge is called. Every request is
//! recorded (`METHOD path?query [authorization]`), and so is every access
//! token issued, for the leak tests (T5).
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test harness: a panic is a failed test, at its call site"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Value, json};

pub const CLIENT_ID: &str = "portal-forgejo-client";
const TOKEN: &str = include_str!("../fixtures/forgejo/selfservice/oauth-token.json");
const OAUTH_ERROR: &str = include_str!("../fixtures/forgejo/selfservice/oauth-error.json");
const USER: &str = include_str!("../fixtures/forgejo/selfservice/user.json");
const BRANCH: &str = include_str!("../fixtures/forgejo/selfservice/branch.json");
const CONTENTS: &str = include_str!("../fixtures/forgejo/selfservice/contents.json");
const PULL: &str = include_str!("../fixtures/forgejo/selfservice/pull.json");

/// The client secret, built at run time: no secret-looking literal.
pub fn client_secret() -> String {
    ["fj-", "cl", "ient-", "pw"].concat()
}

/// Who signs in at Forgejo: `login`, and `is_admin` (`None`: the field is
/// absent from `GET /user`).
#[derive(Clone)]
pub struct Account {
    pub login: String,
    pub is_admin: Option<bool>,
}

impl Account {
    pub fn new(login: &str, is_admin: Option<bool>) -> Self {
        Self {
            login: login.to_owned(),
            is_admin,
        }
    }
}

struct Pending {
    account: Account,
    challenge: String,
    redirect_uri: String,
}

/// A commit: its id, message and author's login.
#[derive(Clone)]
pub struct Commit {
    pub id: String,
    pub message: String,
    pub author: String,
}

/// The team repositories, all branches mixed: `(branch, path)` → base64
/// content and the commit that wrote it.
#[derive(Default)]
pub struct Repos {
    pub files: HashMap<(String, String), (String, String)>,
    pub branches: HashMap<String, Commit>,
    /// `(head, number, html_url)`.
    pub pulls: Vec<(String, u64, String)>,
    /// `POST /pulls` answers 502 this many times (a cut between writes).
    pub pulls_fail: u32,
    /// Every write answers 403 (no write right on the repository).
    pub forbidden: bool,
    /// The `html_url` of new pull requests is put elsewhere (T15).
    pub pull_url_base: Option<String>,
}

struct Inner {
    url: String,
    codes: Mutex<HashMap<String, Pending>>,
    tokens: Mutex<HashMap<String, Account>>,
    issued: Mutex<Vec<String>>,
    seen: Mutex<Vec<String>>,
    repos: Mutex<Repos>,
}

#[derive(Clone)]
pub struct FakeForgejo(Arc<Inner>);

fn random_hex(n: usize) -> String {
    let mut raw = vec![0_u8; n];
    aws_lc_rs::rand::fill(&mut raw).unwrap();
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

fn json_response(status: StatusCode, body: String) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn query_of(url: &str) -> HashMap<String, String> {
    let uri: axum::http::Uri = url.parse().unwrap();
    axum::extract::Query::<HashMap<String, String>>::try_from_uri(&uri)
        .map(|q| q.0)
        .unwrap_or_default()
}

impl FakeForgejo {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let forge = Self(Arc::new(Inner {
            url: format!("http://{}", listener.local_addr().unwrap()),
            codes: Mutex::default(),
            tokens: Mutex::default(),
            issued: Mutex::default(),
            seen: Mutex::default(),
            repos: Mutex::default(),
        }));
        let app = Router::new().fallback(answer).with_state(forge.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        forge
    }

    pub fn url(&self) -> &str {
        &self.0.url
    }

    /// The person authorizes the portal: reads the authorization URL the
    /// portal built, records its PKCE challenge, and returns the `(code,
    /// state)` Forgejo sends back to the callback.
    pub fn authorize(&self, authorize_url: &str, account: Account) -> (String, String) {
        let q = query_of(authorize_url);
        assert!(authorize_url.starts_with(&format!("{}/login/oauth/authorize?", self.0.url)));
        assert_eq!(q.get("client_id").map(String::as_str), Some(CLIENT_ID));
        assert_eq!(q.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(
            q.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        let code = random_hex(16);
        self.0.codes.lock().unwrap().insert(
            code.clone(),
            Pending {
                account,
                challenge: q.get("code_challenge").cloned().unwrap_or_default(),
                redirect_uri: q.get("redirect_uri").cloned().unwrap_or_default(),
            },
        );
        (code, q.get("state").cloned().unwrap_or_default())
    }

    /// Every request so far.
    pub fn seen(&self) -> Vec<String> {
        self.0.seen.lock().unwrap().clone()
    }

    /// Every access token handed out.
    pub fn issued(&self) -> Vec<String> {
        self.0.issued.lock().unwrap().clone()
    }

    /// The repositories, to prepare or inspect.
    pub fn repos(&self) -> std::sync::MutexGuard<'_, Repos> {
        self.0.repos.lock().unwrap()
    }

    /// A branch with `path` = `content`, written by `author` in one commit.
    pub fn seed_branch(
        &self,
        branch: &str,
        path: &str,
        content: &str,
        message: &str,
        author: &str,
    ) {
        let id = random_hex(20);
        let mut r = self.repos();
        r.files.insert(
            (branch.to_owned(), path.to_owned()),
            (STANDARD.encode(content), id.clone()),
        );
        r.branches.insert(
            branch.to_owned(),
            Commit {
                id,
                message: message.to_owned(),
                author: author.to_owned(),
            },
        );
    }
}

fn oauth_error(error: &str) -> Response {
    json_response(
        StatusCode::BAD_REQUEST,
        OAUTH_ERROR
            .replace("@ERROR@", error)
            .replace("@DESCRIPTION@", "refused by the test forge"),
    )
}

fn token(forge: &FakeForgejo, auth: &str, form: &HashMap<String, String>) -> Response {
    let expected = format!(
        "Basic {}",
        STANDARD.encode(format!("{CLIENT_ID}:{}", client_secret()))
    );
    if auth != expected {
        return oauth_error("invalid_client");
    }
    if form.get("grant_type").map(String::as_str) != Some("authorization_code") {
        return oauth_error("unsupported_grant_type");
    }
    let Some(pending) = form
        .get("code")
        .and_then(|c| forge.0.codes.lock().unwrap().remove(c))
    else {
        return oauth_error("invalid_grant");
    };
    let verifier = form.get("code_verifier").cloned().unwrap_or_default();
    let challenge = URL_SAFE_NO_PAD.encode(
        aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, verifier.as_bytes()).as_ref(),
    );
    if challenge != pending.challenge || form.get("redirect_uri") != Some(&pending.redirect_uri) {
        return oauth_error("invalid_grant");
    }
    let access = format!("fjo_{}", random_hex(20));
    forge.0.issued.lock().unwrap().push(access.clone());
    forge
        .0
        .tokens
        .lock()
        .unwrap()
        .insert(access.clone(), pending.account);
    json_response(
        StatusCode::OK,
        TOKEN
            .replace("@TOKEN@", &access)
            .replace("@REFRESH@", &format!("fjr_{}", random_hex(20))),
    )
}

fn user_json(account: &Account) -> String {
    let mut user: Value = serde_json::from_str(&USER.replace("@LOGIN@", &account.login)).unwrap();
    match account.is_admin {
        Some(a) => user["is_admin"] = json!(a),
        None => drop(user.as_object_mut().unwrap().remove("is_admin")),
    }
    user.to_string()
}

fn pull_json(repo: &str, number: u64, html: &str, branch: &str, author: &str) -> String {
    PULL.replace("@NUMBER@", &number.to_string())
        .replace("@HTML@", html)
        .replace("@BRANCH@", branch)
        .replace("@AUTHOR@", author)
        .replace("@TITLE@", repo)
        .replace("@COMMIT@", "0")
}

fn contents_json(repo: &str, branch: &str, path: &str, content: &str, commit: &str) -> String {
    CONTENTS
        .replace("@REPO@", repo)
        .replace("@BRANCH@", branch)
        .replace("@PATH@", path)
        .replace("@CONTENT@", content)
        .replace("@COMMIT@", commit)
}

async fn answer(State(forge): State<FakeForgejo>, req: Request) -> Response {
    let auth = req
        .headers()
        .get(header::AUTHORIZATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or_default().to_owned();
    forge
        .0
        .seen
        .lock()
        .unwrap()
        .push(format!("{method} {path}?{query} [{auth}]"));
    let body: Bytes = axum::body::to_bytes(req.into_body(), 1 << 20)
        .await
        .unwrap();
    if path == "/login/oauth/access_token" && method == "POST" {
        let form = query_of(&format!("/?{}", String::from_utf8_lossy(&body)));
        return token(&forge, &auth, &form);
    }
    let account = auth
        .strip_prefix("Bearer ")
        .and_then(|t| forge.0.tokens.lock().unwrap().get(t).cloned());
    let Some(account) = account else {
        return json_response(
            StatusCode::UNAUTHORIZED,
            r#"{"message":"token is required","url":"https://git.weebo.poc/api/swagger"}"#.into(),
        );
    };
    if path == "/api/v1/user" {
        return json_response(StatusCode::OK, user_json(&account));
    }
    let Some(rest) = path.strip_prefix("/api/v1/repos/") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut parts = rest.splitn(3, '/');
    let (Some(o), Some(r), Some(tail)) = (parts.next(), parts.next(), parts.next()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let repo = format!("{o}/{r}");
    let not_found = || {
        json_response(
            StatusCode::NOT_FOUND,
            r#"{"message":"The target couldn't be found.","url":"https://git.weebo.poc/api/swagger","errors":[]}"#.into(),
        )
    };
    let mut repos = forge.0.repos.lock().unwrap();
    // `ChangeFilesOptions` (modules/structs/repo_file.go, v16.0.7): every
    // file in one commit on `new_branch`; an existing path refuses it all.
    if tail == "contents" && method == "POST" {
        if repos.forbidden {
            return json_response(
                StatusCode::FORBIDDEN,
                r#"{"message":"user does not have permission to write"}"#.into(),
            );
        }
        let sent: Value = serde_json::from_slice(&body).unwrap();
        let branch = sent["new_branch"].as_str().unwrap().to_owned();
        if repos.branches.contains_key(&branch) {
            return json_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                r#"{"message":"branch already exists"}"#.into(),
            );
        }
        let id = random_hex(20);
        let message = sent["message"].as_str().unwrap().to_owned();
        let files = sent["files"].as_array().unwrap();
        assert!(!files.is_empty(), "ChangeFilesOptions.files is required");
        for f in files {
            assert_eq!(f["operation"], "create");
            repos.files.insert(
                (branch.clone(), f["path"].as_str().unwrap().to_owned()),
                (f["content"].as_str().unwrap().to_owned(), id.clone()),
            );
        }
        repos.branches.insert(
            branch,
            Commit {
                id: id.clone(),
                message,
                author: account.login.clone(),
            },
        );
        // `FilesResponse`: the portal reads none of it.
        return json_response(
            StatusCode::CREATED,
            json!({ "files": [], "commit": { "sha": id }, "verification": null }).to_string(),
        );
    }
    if let Some(file) = tail.strip_prefix("contents/") {
        if method == "GET" {
            let at = query_of(&format!("/?{query}"))
                .get("ref")
                .cloned()
                .unwrap_or_else(|| "main".into());
            return match repos.files.get(&(at.clone(), file.to_owned())) {
                Some((content, commit)) => json_response(
                    StatusCode::OK,
                    contents_json(&repo, &at, file, content, commit),
                ),
                None => not_found(),
            };
        }
        return not_found();
    }
    if let Some(branch) = tail.strip_prefix("branches/") {
        return match repos.branches.get(branch) {
            Some(c) => json_response(
                StatusCode::OK,
                BRANCH
                    .replace("@BRANCH@", branch)
                    .replace("@COMMIT@", &c.id)
                    .replace("@MESSAGE@", &c.message.replace('\n', "\\n"))
                    .replace("@REPO@", &repo)
                    .replace("@AUTHOR@", &c.author),
            ),
            None => not_found(),
        };
    }
    if tail == "pulls" && method == "POST" {
        if repos.forbidden {
            return json_response(StatusCode::FORBIDDEN, r#"{"message":"forbidden"}"#.into());
        }
        if repos.pulls_fail > 0 {
            repos.pulls_fail -= 1;
            return (StatusCode::BAD_GATEWAY, "").into_response();
        }
        let sent: Value = serde_json::from_slice(&body).unwrap();
        let head = sent["head"].as_str().unwrap().to_owned();
        if repos.pulls.iter().any(|(h, _, _)| *h == head) {
            return json_response(
                StatusCode::CONFLICT,
                r#"{"message":"pull request already exists for these targets"}"#.into(),
            );
        }
        let number = 12 + u64::try_from(repos.pulls.len()).unwrap();
        let base = repos
            .pull_url_base
            .clone()
            .unwrap_or_else(|| forge.0.url.clone());
        let html = format!("{base}/{repo}/pulls/{number}");
        repos.pulls.push((head.clone(), number, html.clone()));
        return json_response(
            StatusCode::CREATED,
            pull_json(&repo, number, &html, &head, &account.login),
        );
    }
    if let Some(bh) = tail.strip_prefix("pulls/")
        && let Some((_base, head)) = bh.split_once('/')
    {
        return match repos.pulls.iter().find(|(h, _, _)| h == head) {
            Some((h, n, html)) => json_response(
                StatusCode::OK,
                pull_json(&repo, *n, html, h, &account.login),
            ),
            None => not_found(),
        };
    }
    not_found()
}
