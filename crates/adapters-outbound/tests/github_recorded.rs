//! The `github` client (GitHub App) against recorded answers, written from
//! GitHub's REST documentation (no App is created, nothing real called):
//! the App's JWT and its read-only installation token, each line of RFC
//! 0007 §4.3's table, an uninstalled App (§4.3: unreachable, not a refusal),
//! redirects (T8), the key and tokens never in a failure (T10), `GET` only
//! but for the token creation, itself restricted to reading (T11), and the
//! App installed on chosen repositories (T7).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

use catalog_adapters_outbound::github::{AppKey, GithubForge};
use catalog_application::components::{BranchHead, FileRead, Forge, ForgeFailure};
use catalog_domain::interfaces::RepoPath;
use catalog_domain::slug::Slug;
use testkit::github::{APP_ID, INSTALLATION_TOKEN, RecordedGithub, app_key};

const DESCRIPTOR: &str = include_str!("../../testkit/fixtures/forgejo/catalog-info.yaml");

fn slug(s: &str) -> Slug {
    Slug::parse(s).unwrap()
}

#[tokio::test]
async fn every_answer_of_the_table_reads_as_the_rfc_says() {
    let (pem, public) = app_key();
    let recorded = RecordedGithub::start(public).await;
    let forge = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(pem.as_bytes()).unwrap(),
        None,
    )
    .unwrap();
    let image = slug("batleforc/WeeboDevImage");

    // RFC 0008 phase 2: a root file at the head commit, raw.
    let head = "f0e1d2c3b4a5968778695a4b3c2d1e0f12345678";
    assert_eq!(
        forge
            .tech_file(&image, head, &RepoPath::parse("Containerfile").unwrap())
            .await
            .unwrap(),
        FileRead::Found(b"FROM node:26-slim\n".to_vec())
    );
    assert_eq!(
        forge
            .tech_file(&image, head, &RepoPath::parse("Dockerfile").unwrap())
            .await
            .unwrap(),
        FileRead::Absent
    );

    // RFC 0014 §6.2: the recursive tree in one call; `truncated` is too large.
    let t = forge.tree(&image, head).await.unwrap();
    assert_eq!(t.pages, 1);
    match t.read {
        catalog_application::components::TreeRead::Listed(e) => assert_eq!(e.len(), 3),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        forge.tree(&slug("x/big"), head).await.unwrap().read,
        catalog_application::components::TreeRead::TooLarge
    );

    let meta = forge.repo(&image).await.unwrap();
    assert_eq!(meta.default_branch, "main");
    assert!(!meta.private && !meta.archived);
    assert_eq!(
        meta.url.as_deref(),
        Some("https://github.com/batleforc/WeeboDevImage")
    );
    match forge.descriptor(&image, "main").await.unwrap() {
        FileRead::Found(b) => assert_eq!(b, DESCRIPTOR.as_bytes()),
        other => panic!("{other:?}"),
    }
    // RFC 0010 §4.2, §6.P.9: `protected` comes with the head, no other call.
    assert_eq!(
        forge.head(&image, "main").await.unwrap(),
        BranchHead {
            commit: "f0e1d2c3b4a5968778695a4b3c2d1e0f12345678".into(),
            protected: Some(false),
        }
    );
    // 304: the conditional request reuses the cached answer.
    assert_eq!(forge.repo(&image).await.unwrap(), meta);
    assert_eq!(
        forge.descriptor(&slug("x/nofile"), "main").await.unwrap(),
        FileRead::Absent
    );
    assert_eq!(
        forge.descriptor(&slug("x/big"), "main").await.unwrap(),
        FileRead::TooLarge
    );
    for (s, code) in [
        ("x/gone", "HTTP 404"),
        ("x/broken", "HTTP 502"),
        ("x/moved", "HTTP 301"),
    ] {
        assert_eq!(
            forge.repo(&slug(s)).await.unwrap_err(),
            ForgeFailure::Unreachable(code.into()),
            "{s}"
        );
    }
    assert_eq!(
        forge.repo(&slug("x/busy")).await.unwrap_err(),
        ForgeFailure::Quota {
            retry_after_secs: Some(60)
        }
    );
    assert_eq!(
        forge.repo(&slug("x/quota")).await.unwrap_err(),
        ForgeFailure::Quota {
            retry_after_secs: Some(120)
        }
    );
    // §4.3: the App uninstalled (or not on this account) answers 404: the
    // access's doing, the last state is kept, nothing is emptied.
    assert_eq!(
        forge.repo(&slug("gone/repo")).await.unwrap_err(),
        ForgeFailure::Unreachable("HTTP 404".into())
    );

    let seen = recorded.seen();
    // One installation per owner, one token for the hour: two owners known
    // (`batleforc`, `x`), one installation, one token.
    let tokens = recorded.token_requests();
    assert_eq!(tokens.len(), 1, "{seen:?}");
    // T11: the token asks for reading only, whatever the App holds.
    assert_eq!(
        tokens[0],
        serde_json::json!({ "permissions": { "contents": "read", "metadata": "read" } })
    );
    // T11: GET only, but for the token creation.
    for line in &seen {
        assert!(
            line.starts_with("GET ")
                || line.starts_with("POST /app/installations/77/access_tokens?"),
            "{line}"
        );
    }
    // The repository calls carry the installation token; the App calls its JWT.
    assert!(
        seen.iter()
            .filter(|l| l.contains("/installation?"))
            .all(|l| l.ends_with("[app-jwt]"))
    );
    assert!(
        seen.iter()
            .filter(|l| l.starts_with("GET /repos/") && !l.contains("/installation?"))
            .all(|l| l.ends_with(&format!("[Bearer {INSTALLATION_TOKEN}]"))),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|l| l.contains("contents/catalog-info.yaml?ref=main"))
    );
    // T8: the redirect is not followed.
    assert!(
        !seen.iter().any(|l| l.contains("evil")),
        "redirect followed"
    );
}

/// T10: a failure is a code: neither the key, nor the JWT, nor the token.
#[tokio::test]
async fn a_failure_never_carries_a_credential() {
    let (pem, public) = app_key();
    let recorded = RecordedGithub::start(public).await;
    let forge = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(pem.as_bytes()).unwrap(),
        None,
    )
    .unwrap();
    forge.repo(&slug("batleforc/WeeboDevImage")).await.unwrap();
    let err = format!("{:?}", forge.repo(&slug("x/broken")).await.unwrap_err());
    assert!(!err.contains(INSTALLATION_TOKEN) && !err.contains("BEGIN") && !err.contains("ey"));
    // A JWT signed by another key is refused by GitHub: unreachable, no more.
    let (other, _) = app_key();
    let stranger = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(other.as_bytes()).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(
        stranger
            .repo(&slug("batleforc/WeeboDevImage"))
            .await
            .unwrap_err(),
        ForgeFailure::Unreachable("HTTP 401".into())
    );
}

/// RFC 0008 phase 4 (T4): a `$text` relative path, raw, at the head commit.
#[tokio::test]
async fn a_definition_is_read_by_its_path_at_the_head() {
    let (pem, public) = app_key();
    let recorded = RecordedGithub::start(public).await;
    let forge = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(pem.as_bytes()).unwrap(),
        None,
    )
    .unwrap();
    let path = catalog_domain::interfaces::RepoPath::parse("docs/openapi.yaml").unwrap();
    assert_eq!(
        forge
            .repo_file(
                &slug("batleforc/WeeboDevImage"),
                "f0e1d2c3b4a5968778695a4b3c2d1e0f12345678",
                &path
            )
            .await
            .unwrap(),
        FileRead::Found(testkit::forgejo::OPENAPI.as_bytes().to_vec())
    );
}

/// RFC 0017 T6: GitHub's first page of tags (100, ≈ 35 KiB, past what a
/// raw answer may keep for a `304`) is kept reduced with its ETag, so the
/// next read is conditional and served from it; a `403` is `Forbidden`.
#[tokio::test]
async fn tags_page_is_conditional_after_first_read() {
    let (pem, public) = app_key();
    let recorded = RecordedGithub::start(public).await;
    let forge = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(pem.as_bytes()).unwrap(),
        None,
    )
    .unwrap();
    assert!(testkit::github::tags_page().len() > 32 * 1024);
    let image = slug("batleforc/WeeboDevImage");
    let first = forge.tags(&image).await.unwrap();
    assert_eq!(first.tags.len(), 100);
    assert!(first.full, "100 is GitHub's page bound");
    assert_eq!(
        first.tags[0],
        ("v0.100.0".to_owned(), format!("{:0>40x}", 100))
    );
    let second = forge.tags(&image).await.unwrap();
    assert_eq!(second, first, "the reduced list, from the 304");
    let asked: Vec<String> = recorded
        .seen()
        .into_iter()
        .filter(|l| l.contains("/tags?"))
        .collect();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(
        asked
            .iter()
            .all(|l| l.starts_with("GET /repos/batleforc/WeeboDevImage/tags?per_page=100 ")),
        "{asked:?}"
    );
    assert_eq!(
        forge.tags(&slug("x/denied")).await.unwrap_err(),
        ForgeFailure::Forbidden
    );
}

/// RFC 0017 §6.2: GitHub's release of a tag, its `body` as written (the
/// pass cleans it); `404` is no release; `403` is `Forbidden`; a hostile
/// tag is never asked (T9).
#[tokio::test]
async fn github_release_is_read_or_absent() {
    let (pem, public) = app_key();
    let recorded = RecordedGithub::start(public).await;
    let forge = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(pem.as_bytes()).unwrap(),
        None,
    )
    .unwrap();
    let image = slug("batleforc/WeeboDevImage");
    let body = forge.release(&image, "v0.7.0").await.unwrap().unwrap();
    assert!(
        body.starts_with("## What's Changed\r\n* **auth**"),
        "{body}"
    );
    assert_eq!(forge.release(&image, "v0.6.0").await.unwrap(), None);
    assert_eq!(
        forge
            .release(&slug("x/denied"), "v1.0.0")
            .await
            .unwrap_err(),
        ForgeFailure::Forbidden
    );
    let before = recorded.seen().len();
    assert_eq!(
        forge
            .release(&image, "%2e%2e/%2e%2e/x/y/releases/tags/v1")
            .await
            .unwrap(),
        None
    );
    assert_eq!(recorded.seen().len(), before, "no call for a hostile tag");
}
