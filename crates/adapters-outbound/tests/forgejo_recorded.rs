//! The `forgejo` client against recorded answers (written from Forgejo's
//! `/api/v1` documentation, no real forge): each line of RFC 0007 §4.3's
//! table of answers, conditional requests, redirects (T8), the token in
//! the header only (T10), `GET` only (T11).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_application::components::{BranchHead, FileRead, Forge, ForgeFailure, TreeRead};
use catalog_domain::interfaces::RepoPath;
use catalog_domain::slug::Slug;
use testkit::forgejo::RecordedForgejo;

const DESCRIPTOR: &str = include_str!("../../testkit/fixtures/forgejo/catalog-info.yaml");

fn path(s: &str) -> RepoPath {
    RepoPath::parse(s).unwrap()
}

fn slug(s: &str) -> Slug {
    Slug::parse(s).unwrap()
}

#[tokio::test]
async fn every_answer_of_the_table_reads_as_the_rfc_says() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(
        &recorded.url,
        Some(ForgeToken::new("s3cr3t\n".into())),
        None,
    )
    .unwrap();
    let image = slug("batleforc-org/WeeboDevImage");

    // RFC 0008 phase 2: root files at the head commit; absent is 404;
    // a commit that could move the path is refused before any call.
    let head = testkit::forgejo::HEAD;
    assert_eq!(
        forge
            .tech_file(&image, head, &path("mise.lock"))
            .await
            .unwrap(),
        FileRead::Found(testkit::forgejo::MISE_LOCK.as_bytes().to_vec())
    );
    assert_eq!(
        forge
            .tech_file(&image, head, &path(".mise.toml"))
            .await
            .unwrap(),
        FileRead::Absent
    );
    assert!(
        forge
            .tech_file(&image, "../x", &path("mise.lock"))
            .await
            .is_err()
    );
    assert!(recorded.seen().iter().any(|r| r.starts_with(&format!(
        "GET batleforc-org/WeeboDevImage/raw/.mise.toml?ref={head}"
    ))));

    // 200: repository, descriptor, head.
    let meta = forge.repo(&image).await.unwrap();
    assert_eq!(meta.default_branch, "main");
    assert!(!meta.private && !meta.archived);
    assert_eq!(
        meta.url.as_deref(),
        Some("https://git.weebo.poc/batleforc-org/WeeboDevImage")
    );
    match forge.descriptor(&image, "main").await.unwrap() {
        FileRead::Found(b) => assert_eq!(b, DESCRIPTOR.as_bytes()),
        other => panic!("{other:?}"),
    }
    // RFC 0010 §4.2, §6.P.9: `protected` comes with the head, no other call.
    assert_eq!(
        forge.head(&image, "main").await.unwrap(),
        BranchHead {
            commit: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678".into(),
            protected: Some(false),
        }
    );
    // 304: the conditional request reuses the cached answer.
    assert_eq!(forge.repo(&image).await.unwrap(), meta);

    // 404 on the file: not confirmed (Absent), not unreachable.
    assert_eq!(
        forge.descriptor(&slug("x/nofile"), "main").await.unwrap(),
        FileRead::Absent
    );
    // A descriptor over 64 KiB is cut, never buffered whole.
    assert_eq!(
        forge.descriptor(&slug("x/big"), "main").await.unwrap(),
        FileRead::TooLarge
    );
    // 404 / 401 on the repository, 403 without quota, 5xx: the forge or the access.
    for (s, code) in [
        ("x/gone", "HTTP 404"),
        ("x/private", "HTTP 401"),
        ("x/denied", "HTTP 403"),
        ("x/broken", "HTTP 502"),
    ] {
        assert_eq!(
            forge.repo(&slug(s)).await.unwrap_err(),
            ForgeFailure::Unreachable(code.into()),
            "{s}"
        );
    }
    // 429 and 403 with an exhausted quota: wait.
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
    // T8: a redirect is not followed; a branch name that walks the path is refused.
    assert_eq!(
        forge.repo(&slug("x/moved")).await.unwrap_err(),
        ForgeFailure::Unreachable("HTTP 302".into())
    );
    assert!(forge.repo(&slug("x/badbranch")).await.is_err());

    let seen = recorded.seen();
    // T11: GET only. T10: the token travels in the header, trimmed.
    assert!(seen.iter().all(|l| l.starts_with("GET ")), "{seen:?}");
    assert!(
        seen.iter().all(|l| l.ends_with("[token s3cr3t]")),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|l| l.contains("raw/catalog-info.yaml?ref=main")),
        "{seen:?}"
    );
    assert!(
        !seen.iter().any(|l| l.contains("evil")),
        "redirect followed"
    );
}

/// T10: what a failure says is a code, never the token.
#[tokio::test]
async fn a_failure_never_carries_the_token() {
    let recorded = RecordedForgejo::start().await;
    let forge =
        ForgejoForge::new(&recorded.url, Some(ForgeToken::new("s3cr3t".into())), None).unwrap();
    let err = forge.repo(&slug("x/private")).await.unwrap_err();
    assert!(!format!("{err:?}").contains("s3cr3t"));
    let down = ForgejoForge::new(
        "http://127.0.0.1:9",
        Some(ForgeToken::new("s3cr3t".into())),
        None,
    )
    .unwrap();
    let err = down.repo(&slug("x/y")).await.unwrap_err();
    assert_eq!(err, ForgeFailure::Down("transport error".into()));
}

/// RFC 0008 phase 4 (T4): a `$text` relative path, read raw at the head
/// commit; the forge is asked that exact path, nothing else.
#[tokio::test]
async fn a_definition_is_read_by_its_path_at_the_head() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(&recorded.url, None, None).unwrap();
    let image = slug("batleforc-org/WeeboDevImage");
    let path = catalog_domain::interfaces::RepoPath::parse("./docs/openapi.yaml").unwrap();
    let head = testkit::forgejo::HEAD;
    assert_eq!(
        forge.repo_file(&image, head, &path).await.unwrap(),
        FileRead::Found(testkit::forgejo::OPENAPI.as_bytes().to_vec())
    );
    let none = catalog_domain::interfaces::RepoPath::parse("docs/none.json").unwrap();
    assert_eq!(
        forge.repo_file(&image, head, &none).await.unwrap(),
        FileRead::Absent
    );
    assert_eq!(
        recorded.seen(),
        [
            format!("GET batleforc-org/WeeboDevImage/raw/docs/openapi.yaml?ref={head} []"),
            format!("GET batleforc-org/WeeboDevImage/raw/docs/none.json?ref={head} []"),
        ]
    );
}

/// RFC 0014 §6.2: the tree in pages of 1000, done once `page × 1000`
/// reaches `total_count` (Forgejo's `truncated` is not read); past 5
/// pages, too large; tree URLs are never cached (a commit in the path).
#[tokio::test]
async fn tree_pages_are_bounded() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(&recorded.url, None, None).unwrap();
    let head = testkit::forgejo::HEAD;
    let a = forge
        .tree(&slug("batleforc-org/WeeboDevImage"), head)
        .await
        .unwrap();
    assert_eq!(a.pages, 2);
    let TreeRead::Listed(entries) = a.read else {
        panic!("listed")
    };
    let kept = catalog_domain::technologies::tree::filter(&entries);
    let paths: Vec<&str> = kept.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        ["Containerfile", "mise.lock", "ui/package.json"],
        "a link is not read"
    );
    assert!(recorded.seen().iter().any(|r| r.contains(&format!(
        "git/trees/{head}?recursive=true&per_page=1000&page=2"
    ))));
    let huge = forge.tree(&slug("x/huge"), head).await.unwrap();
    assert_eq!((huge.read, huge.pages), (TreeRead::TooLarge, 5));
    assert!(forge.tree(&slug("x/huge"), "../x").await.is_err());
}

/// RFC 0017 §6.2: Forgejo's tags, `limit=50`; reduced to `(tag, commit)`,
/// a name that could move a path dropped (T9); conditional after the
/// first read; 50 is a full page; past 2 MiB, a full page without tags;
/// `403` is `Forbidden`.
#[tokio::test]
async fn forgejo_tags_are_reduced_and_conditional() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(&recorded.url, None, None).unwrap();
    let image = slug("batleforc-org/WeeboDevImage");
    let page = forge.tags(&image).await.unwrap();
    let names: Vec<&str> = page.tags.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        names,
        [
            "v0.7.0", "v0.6.0", "v0.5.0", "v0.4.0", "v0.3.0", "v0.2.0", "v0.1.0"
        ]
    );
    assert_eq!(page.tags[0].1, format!("{:0>40x}", 0));
    assert!(!page.full);
    assert_eq!(forge.tags(&image).await.unwrap(), page, "from the 304");
    assert!(
        recorded
            .seen()
            .iter()
            .any(|l| l.starts_with("GET batleforc-org/WeeboDevImage/tags?limit=50 "))
    );

    let full = forge.tags(&slug("x/full")).await.unwrap();
    assert_eq!((full.tags.len(), full.full), (50, true));
    let big = forge.tags(&slug("x/big")).await.unwrap();
    assert_eq!((big.tags.len(), big.full), (0, true), "2 MiB bound");
    assert_eq!(
        forge.tags(&slug("x/denied")).await.unwrap_err(),
        ForgeFailure::Forbidden
    );
    assert!(forge.tags(&slug("x/quota")).await.is_err());
}

/// RFC 0017 §6.2: Forgejo's release of a tag, its `body`; `404` is no
/// release; `403` is `Forbidden`.
#[tokio::test]
async fn forgejo_release_is_read_or_absent() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(&recorded.url, None, None).unwrap();
    let image = slug("batleforc-org/WeeboDevImage");
    assert_eq!(
        forge.release(&image, "v0.7.0").await.unwrap().as_deref(),
        Some("- (**ui**) a [graph](https://git.weebo.poc/x) that scales"),
        "raw: the pass cleans it"
    );
    assert_eq!(forge.release(&image, "v0.6.0").await.unwrap(), None);
    assert_eq!(
        forge
            .release(&slug("x/denied"), "v1.0.0")
            .await
            .unwrap_err(),
        ForgeFailure::Forbidden
    );
    assert!(
        recorded
            .seen()
            .iter()
            .any(|l| l.starts_with("GET batleforc-org/WeeboDevImage/releases/tags/v0.7.0?"))
    );
}

/// T9: a tag that would climb out of the repository (`%2e%2e` is `..` to
/// a URL parser) never reaches the forge: no call at all, no release.
#[tokio::test]
async fn encoded_dot_tag_never_reads_another_repo() {
    let recorded = RecordedForgejo::start().await;
    let forge = ForgejoForge::new(&recorded.url, None, None).unwrap();
    let image = slug("batleforc-org/WeeboDevImage");
    for tag in [
        "%2e%2e/%2e%2e/x/y/releases/tags/v1",
        "%2e%2e",
        "..",
        "../../x/y/releases/tags/v0.7.0",
        "v0.7.0/../../../x",
        "v0.7.0?x=1",
    ] {
        assert_eq!(forge.release(&image, tag).await.unwrap(), None, "{tag}");
    }
    assert_eq!(recorded.seen(), Vec::<String>::new());
}
