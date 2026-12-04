//! The `gitlab` client against recorded answers (written from GitLab's
//! `/api/v4` documentation, nothing real called): the table of answers,
//! the project id kept in one segment (T8), redirects not followed (T8),
//! the token in the header only (T10), `GET` only (T11).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

use catalog_adapters_outbound::forgejo::ForgeToken;
use catalog_adapters_outbound::gitlab::GitlabForge;
use catalog_application::components::{BranchHead, FileRead, Forge, ForgeFailure};
use catalog_domain::interfaces::RepoPath;
use catalog_domain::slug::Slug;
use testkit::gitlab::RecordedGitlab;

fn slug(s: &str) -> Slug {
    Slug::parse(s).unwrap()
}

#[tokio::test]
async fn every_answer_of_the_table_reads_as_the_rfc_says() {
    let recorded = RecordedGitlab::start().await;
    let forge = GitlabForge::new(
        &recorded.url,
        Some(ForgeToken::new("glpat-s3cr3t\n".into())),
        None,
    )
    .unwrap();
    let test = slug("batleforc/weebo-test");
    // RFC 0008 phase 2: a root file at the head commit, raw.
    assert_eq!(
        forge
            .tech_file(
                &test,
                "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567",
                &RepoPath::parse(".mise.toml").unwrap()
            )
            .await
            .unwrap(),
        FileRead::Found(b"[tools]\npython = \"3.12\"\n".to_vec())
    );
    // RFC 0014 §6.2, T9: two keyset pages; the second asked of the
    // configured host with the token alone, never of the `Link`'s host.
    let head = "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567";
    let t = forge.tree(&test, head).await.unwrap();
    assert_eq!(t.pages, 2);
    match &t.read {
        catalog_application::components::TreeRead::Listed(e) => assert_eq!(e.len(), 3),
        other => panic!("{other:?}"),
    }
    let second = recorded
        .seen()
        .into_iter()
        .find(|r| r.contains("page_token"))
        .unwrap();
    assert!(
        second.starts_with("GET batleforc%2Fweebo-test/repository/tree?recursive=true&ref=")
            && second.contains("&page_token=t2 "),
        "{second}"
    );
    assert!(!recorded.seen().iter().any(|r| r.contains("evil")));
    assert_eq!(
        forge
            .tech_file(&test, head, &RepoPath::parse("ui/package.json").unwrap())
            .await
            .unwrap(),
        FileRead::Found(br#"{"packageManager":"pnpm@10.33.0"}"#.to_vec())
    );

    let meta = forge.repo(&test).await.unwrap();
    assert_eq!(meta.default_branch, "main");
    assert!(!meta.private && !meta.archived);
    assert_eq!(
        meta.url.as_deref(),
        Some("https://gitlab.com/batleforc/weebo-test")
    );
    assert!(
        matches!(forge.descriptor(&test, "main").await.unwrap(), FileRead::Found(b) if b.starts_with(b"apiVersion"))
    );
    // RFC 0010 §4.2, §6.P.9: `protected` comes with the head, no other call.
    assert_eq!(
        forge.head(&test, "main").await.unwrap(),
        BranchHead {
            commit: "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567".into(),
            protected: Some(true),
        }
    );
    assert!(forge.head(&test, "release/1.0").await.is_ok());
    assert_eq!(
        forge
            .descriptor(&slug("batleforc/weebo-test"), "dev")
            .await
            .unwrap(),
        FileRead::Absent
    );
    // `internal` is closed: private.
    let internal = forge.repo(&slug("batleforc/internal")).await.unwrap();
    assert!(internal.private && internal.archived);
    // An empty project has no branch to read.
    assert!(forge.repo(&slug("batleforc/empty")).await.is_err());
    for (s, code) in [
        ("x/gone", "HTTP 404"),
        ("x/broken", "HTTP 502"),
        ("x/moved", "HTTP 302"),
    ] {
        assert_eq!(
            forge.repo(&slug(s)).await.unwrap_err(),
            ForgeFailure::Unreachable(code.into()),
            "{s}"
        );
    }
    assert_eq!(
        forge.repo(&slug("x/quota")).await.unwrap_err(),
        ForgeFailure::Quota {
            retry_after_secs: Some(30)
        }
    );
    let seen = recorded.seen();
    assert!(seen.iter().all(|l| l.starts_with("GET ")), "{seen:?}");
    assert!(
        seen.iter().all(|l| l.ends_with("[Bearer glpat-s3cr3t]")),
        "{seen:?}"
    );
    assert!(
        !seen.iter().any(|l| l.contains("evil")),
        "redirect followed"
    );
    let err = format!("{:?}", forge.repo(&slug("x/broken")).await.unwrap_err());
    assert!(!err.contains("s3cr3t"));
}

/// A public test repository needs no token (decision Q11).
#[tokio::test]
async fn a_public_project_reads_without_a_token() {
    let recorded = RecordedGitlab::start().await;
    let forge = GitlabForge::new(&recorded.url, None, None).unwrap();
    forge.repo(&slug("batleforc/weebo-test")).await.unwrap();
    assert!(recorded.seen().iter().all(|l| l.ends_with("[]")));
}

/// RFC 0008 phase 4 (T4, T8): a `$text` relative path, as one encoded
/// segment of GitLab's files API.
#[tokio::test]
async fn a_definition_is_read_by_its_path_as_one_segment() {
    let recorded = RecordedGitlab::start().await;
    let forge = GitlabForge::new(&recorded.url, None, None).unwrap();
    let path = catalog_domain::interfaces::RepoPath::parse("docs/openapi.yaml").unwrap();
    assert_eq!(
        forge
            .repo_file(
                &slug("batleforc/weebo-test"),
                "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567",
                &path
            )
            .await
            .unwrap(),
        FileRead::Found(testkit::forgejo::OPENAPI.as_bytes().to_vec())
    );
}

/// RFC 0017 §6.2: GitLab's tags (`per_page=100`) carry messages and
/// releases; only `(tag, commit.id)` is kept (not `target`, an annotated
/// tag's own object), conditional after the first read; past 2 MiB, a
/// full page without tags; `403` is `Forbidden`.
#[tokio::test]
async fn gitlab_tags_are_reduced_and_conditional() {
    let recorded = RecordedGitlab::start().await;
    let forge = GitlabForge::new(&recorded.url, None, None).unwrap();
    let test = slug("batleforc/weebo-test");
    let page = forge.tags(&test).await.unwrap();
    assert_eq!(
        page.tags,
        [
            (
                "v1.1.0".to_owned(),
                "1b2c3d4e5f60718293a4b5c6d7e8f90123456789".to_owned()
            ),
            (
                "v1.0.0".to_owned(),
                "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567".to_owned()
            ),
        ]
    );
    assert!(!page.full);
    assert_eq!(forge.tags(&test).await.unwrap(), page, "from the 304");
    assert!(
        recorded
            .seen()
            .iter()
            .any(|l| l.starts_with("GET batleforc%2Fweebo-test/repository/tags?per_page=100 "))
    );
    let big = forge.tags(&slug("x/big")).await.unwrap();
    assert_eq!((big.tags.len(), big.full), (0, true), "2 MiB bound");
    assert_eq!(
        forge.tags(&slug("x/denied")).await.unwrap_err(),
        ForgeFailure::Forbidden
    );
}

/// RFC 0017 §6.2: GitLab's release says `description`; `404` is no
/// release; `403` is `Forbidden`; a hostile tag is never asked (T9).
#[tokio::test]
async fn gitlab_release_is_read_or_absent() {
    let recorded = RecordedGitlab::start().await;
    let forge = GitlabForge::new(&recorded.url, None, None).unwrap();
    let test = slug("batleforc/weebo-test");
    assert_eq!(
        forge.release(&test, "v1.1.0").await.unwrap().as_deref(),
        Some("### Added\n- __release__ notes")
    );
    assert_eq!(forge.release(&test, "v1.0.0").await.unwrap(), None);
    assert_eq!(
        forge
            .release(&slug("x/denied"), "v1.0.0")
            .await
            .unwrap_err(),
        ForgeFailure::Forbidden
    );
    assert_eq!(
        forge
            .release(&test, "%2e%2e%2f%2e%2e%2fother")
            .await
            .unwrap(),
        None
    );
    let asked: Vec<String> = recorded
        .seen()
        .into_iter()
        .filter(|l| l.contains("/releases/"))
        .collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(asked[0].starts_with("GET batleforc%2Fweebo-test/releases/v1.1.0?"));
}
