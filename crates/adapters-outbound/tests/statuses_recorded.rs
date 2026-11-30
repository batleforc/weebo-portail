//! RFC 0008 phase 3: the statuses of a head commit, read by the three
//! clients against recorded answers (written from each forge's REST
//! documentation [R6][R7][R10], nothing real is called), then parsed as the
//! pass does, with the forge's host for the links.
//! - §6.P.3: a failing `build` is read as a failure, with its link to the
//!   run on the forge;
//! - §4.3: a `403` that is not a quota is `Forbidden`
//!   (`ForgePermissionMissing`), never a project without CI;
//! - T10: no request asks for a log, a job or a run: only the statuses;
//! - T11: `GET` only (and, for the App, its token, which asks reads only:
//!   `contents`, `metadata`, `statuses`, `checks`).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_adapters_outbound::github::{AppKey, GithubForge};
use catalog_adapters_outbound::gitlab::GitlabForge;
use catalog_api::StatusState;
use catalog_application::components::{Forge, ForgeFailure};
use catalog_domain::build::parse_answers;
use catalog_domain::slug::Slug;
use testkit::forgejo::{HEAD, RecordedForgejo};
use testkit::github::{APP_ID, RecordedGithub, app_key};
use testkit::gitlab::RecordedGitlab;

fn slug(s: &str) -> Slug {
    Slug::parse(s).unwrap()
}

/// T10: what a log read would look like on any of the three forges.
fn no_log_read(seen: &[String]) {
    for line in seen {
        let path = line.split(['?', ' ']).nth(1).unwrap_or_default();
        for word in [
            "/logs",
            "/jobs/",
            "/trace",
            "/actions/",
            "/runs/",
            "/artifacts",
        ] {
            assert!(!path.contains(word), "{line}");
        }
    }
}

#[tokio::test]
async fn forgejo_reads_the_combined_status_only() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(&recorded.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let bodies = forge
        .commit_statuses(&slug("batleforc-org/WeeboDevImage"), HEAD)
        .await
        .unwrap();
    let s = parse_answers(&bodies, "git.weebo.poc").unwrap();
    assert_eq!(s.len(), 3);
    assert_eq!(
        (s[0].name.as_str(), s[0].state),
        ("build", StatusState::Failure)
    );
    assert_eq!(
        s[0].link.as_deref(),
        Some("https://git.weebo.poc/batleforc-org/WeeboDevImage/actions/runs/42")
    );
    assert_eq!(
        forge
            .commit_statuses(&slug("x/denied"), HEAD)
            .await
            .unwrap_err(),
        ForgeFailure::Forbidden
    );
    // Elsewhere a 403 stays « unreachable » (RFC 0007 §4.3).
    assert_eq!(
        forge.repo(&slug("x/denied")).await.unwrap_err(),
        ForgeFailure::Unreachable("HTTP 403".into())
    );
    // A commit that would move the path is refused before any call.
    assert!(
        forge
            .commit_statuses(&slug("x/y"), "../../admin")
            .await
            .is_err()
    );
    let seen = recorded.seen();
    assert!(seen.iter().all(|l| l.starts_with("GET ")), "{seen:?}");
    assert!(
        seen.iter()
            .any(|l| l.contains(&format!("commits/{HEAD}/status?")))
    );
    assert!(!seen.iter().any(|l| l.contains("admin")));
    no_log_read(&seen);
}

#[tokio::test]
async fn github_reads_the_statuses_and_check_runs_with_a_read_token() {
    let (pem, public) = app_key();
    let recorded = RecordedGithub::start(public).await;
    let forge = GithubForge::new(
        &recorded.url,
        APP_ID,
        AppKey::from_pem(pem.as_bytes()).unwrap(),
        None,
    )
    .unwrap()
    .with_statuses(true);
    let bodies = forge
        .commit_statuses(&slug("batleforc/WeeboDevImage"), testkit::github::HEAD)
        .await
        .unwrap();
    assert_eq!(bodies.len(), 2);
    let s = parse_answers(&bodies, "github.com").unwrap();
    let got: Vec<(&str, StatusState, bool)> = s
        .iter()
        .map(|s| (s.name.as_str(), s.state, s.link.is_some()))
        .collect();
    // The external CI's link is not on github.com: dropped (T7).
    assert_eq!(
        got,
        [
            ("ci/woodpecker", StatusState::Success, false),
            ("build", StatusState::Failure, true),
            ("clippy", StatusState::Pending, true),
        ]
    );
    // The App without « Checks »: a permission missing, not « no CI ».
    assert_eq!(
        forge
            .commit_statuses(&slug("x/nochecks"), testkit::github::HEAD)
            .await
            .unwrap_err(),
        ForgeFailure::Forbidden
    );
    let tokens = recorded.token_requests();
    assert_eq!(
        tokens[0],
        serde_json::json!({ "permissions": {
            "contents": "read", "metadata": "read", "statuses": "read", "checks": "read"
        } })
    );
    assert!(
        tokens[0]["permissions"]
            .as_object()
            .unwrap()
            .values()
            .all(|v| v == "read")
    );
    let seen = recorded.seen();
    for line in &seen {
        assert!(
            line.starts_with("GET ")
                || line.starts_with("POST /app/installations/77/access_tokens?"),
            "{line}"
        );
    }
    no_log_read(&seen);
}

#[tokio::test]
async fn gitlab_reads_the_commit_statuses_only() {
    let recorded = RecordedGitlab::start().await;
    let forge = GitlabForge::new(&recorded.url, None, None).unwrap();
    let bodies = forge
        .commit_statuses(
            &slug("batleforc/weebo-test"),
            "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567",
        )
        .await
        .unwrap();
    let s = parse_answers(&bodies, "gitlab.com").unwrap();
    assert_eq!(
        s.iter()
            .map(|s| (s.name.as_str(), s.state))
            .collect::<Vec<_>>(),
        [
            ("build", StatusState::Failure),
            ("eslint", StatusState::Pending)
        ]
    );
    // A commit that would be two path segments is refused.
    assert!(forge.commit_statuses(&slug("x/y"), "a/b").await.is_err());
    let seen = recorded.seen();
    assert!(seen.iter().all(|l| l.starts_with("GET ")), "{seen:?}");
    no_log_read(&seen);
}
