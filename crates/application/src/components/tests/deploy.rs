//! RFC 0017 phase 1 in the pass: the commit path (the ref each Application
//! follows, read at the forge's poll), the state, the compare link, the
//! choice of the 32 facets and the bounds of threat T4.

use catalog_api::{CheckValue, DeployVia, FacetsOmitted};
use catalog_domain::AppSource;
use catalog_domain::deploy::TagPage;

use super::*;

pub(super) const URL: &str = "https://git.weebo.poc/batleforc-org/WeeboDevImage";
pub(super) const MAIN: &str = "1111111111111111111111111111111111111111";
pub(super) const DEV: &str = "2222222222222222222222222222222222222222";
pub(super) const OLD: &str = "3333333333333333333333333333333333333333";
pub(super) const TAG: &str = "4444444444444444444444444444444444444444";
const TARGET: &str = "team-weebo.weebodevimage";

/// The project's repository, with its page and its head on `main`.
pub(super) fn deploy_forge() -> FakeForge {
    let f = forge();
    f.repo.lock().unwrap().insert(
        IMAGE.into(),
        Ok(RepoMeta {
            url: Some(URL.into()),
            ..meta()
        }),
    );
    f.heads.lock().unwrap().insert(IMAGE.into(), MAIN.into());
    f.branches
        .lock()
        .unwrap()
        .insert(format!("{IMAGE} develop"), Ok(DEV.into()));
    f
}

pub(super) fn web_entry(f: &FakeForge) -> ForgeEntry<&FakeForge> {
    entry(f).with_web(ForgeKind::Forgejo, "https://git.weebo.poc")
}

/// An Application reading `repo` at `target`, its last deployment at
/// `deployed`, Argo CD comparing `synced`.
pub(super) fn deployed(
    name: &str,
    repo: &str,
    target: &str,
    deployed: &str,
    synced: &str,
) -> ApplicationView {
    ApplicationView {
        destination_namespace: None,
        name: name.into(),
        namespace: "argocd".into(),
        repo_urls: vec![repo.into()],
        project: None,
        labels: BTreeMap::new(),
        annotations: BTreeMap::new(),
        sync: Some("Synced".into()),
        health: Some("Healthy".into()),
        sources: vec![AppSource {
            repo_url: repo.into(),
            target_revision: target.into(),
            deployed: Some(deployed.into()),
            synced: Some(synced.into()),
            ..Default::default()
        }],
        deployed_at: Some("2026-12-03T10:52:10Z".into()),
        images: Vec::new(),
    }
}

fn facet<'a>(st: &'a ComponentStatus, name: &str) -> &'a Facet {
    st.facets
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("{name} in {:?}", st.facets))
}

pub(super) fn project() -> Store {
    store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )])
}

/// §4.2, path 1: the default branch (already read), another branch (read
/// once), a `404` that makes a tag and is no forge failure, a pinned
/// commit, a ref that may not enter a path, an Application of another
/// repository; the state from `sync.status` and `sync.revision`.
#[tokio::test]
async fn the_commit_path_follows_the_ref_of_each_application() {
    let f = deploy_forge();
    let s = project();
    let mut foreign = deployed("foreign", "https://github.com/x/y", "main", OLD, OLD);
    foreign
        .labels
        .insert(catalog_api::LABEL_COMPONENT.into(), TARGET.into());
    let mut out_of_sync = deployed("out-of-sync", URL, "", MAIN, MAIN);
    out_of_sync.sync = Some("OutOfSync".into());
    let apps = [
        deployed("default", URL, "", OLD, MAIN),
        deployed("behind", &format!("{URL}.git"), "HEAD", OLD, OLD),
        deployed("develop", URL, "develop", DEV, DEV),
        deployed("tag", URL, "v2.1.0", TAG, TAG),
        deployed("pinned", URL, OLD, OLD, OLD),
        deployed("bad", URL, "../admin", OLD, OLD),
        out_of_sync,
        foreign,
    ];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass
        .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.beats, ["forgejo"], "a 404 on a ref is no failure: {r:?}");
    let st = status_of(&s, "weebodevimage");

    // Synced at the head of main, though the last deployment is older: a
    // commit that does not touch its paths leaves it up to date.
    let d = facet(&st, "default");
    assert_eq!(d.state, Some(DeployState::UpToDate));
    assert_eq!(
        d.revision.as_deref(),
        Some(OLD),
        "the history's, never sync's"
    );
    assert_eq!(d.via, Some(DeployVia::Commit));
    assert_eq!((d.tracked_ref.as_deref(), d.pinned), (Some("main"), false));
    assert_eq!(d.compare_url, None, "no link when up to date");

    let b = facet(&st, "behind");
    assert_eq!(b.state, Some(DeployState::Behind));
    assert_eq!(
        b.compare_url.as_deref(),
        Some(&*format!("{URL}/compare/{OLD}...main"))
    );
    assert_eq!(
        facet(&st, "out-of-sync").state,
        Some(DeployState::Behind),
        "OutOfSync is never up to date"
    );

    let d = facet(&st, "develop");
    assert_eq!(d.state, Some(DeployState::UpToDate));
    assert_eq!(d.tracked_ref.as_deref(), Some("develop"));

    let t = facet(&st, "tag");
    assert_eq!(t.state, Some(DeployState::Behind));
    assert_eq!((t.tracked_ref.as_deref(), t.pinned), (Some("v2.1.0"), true));
    assert_eq!(
        t.compare_url.as_deref(),
        Some(&*format!("{URL}/compare/{TAG}...main")),
        "a tag is compared with the default branch"
    );

    let p = facet(&st, "pinned");
    assert_eq!(p.state, Some(DeployState::Behind));
    assert_eq!((p.tracked_ref.as_deref(), p.pinned), (Some(OLD), true));

    let bad = facet(&st, "bad");
    assert_eq!(bad.state, Some(DeployState::NotComparable));
    assert_eq!(bad.state_reason, Some(DeployStateReason::RefInvalid));

    let foreign = facet(&st, "foreign");
    assert_eq!(foreign.state, Some(DeployState::NotComparable));
    assert_eq!(
        foreign.state_reason,
        Some(DeployStateReason::NoProjectSource)
    );
    assert_eq!(foreign.revision, None);

    let calls = f.calls.lock().unwrap().clone();
    let refs: Vec<&String> = calls
        .iter()
        .filter(|c| c.starts_with(&format!("head {IMAGE} ")))
        .collect();
    assert_eq!(
        refs,
        [
            &format!("head {IMAGE} develop"),
            &format!("head {IMAGE} v2.1.0")
        ],
        "one read per ref, none for the default branch, a commit or a bad name"
    );
    assert_eq!(
        r.deployments.map(|d| d[&DeployState::Behind]),
        Some(4),
        "catalog_deployments{{state}}"
    );
}

/// T6: two passes without a deployment write the `Component` once, and
/// the refs wait for the forge's next poll.
#[tokio::test]
async fn two_passes_write_once() {
    let f = deploy_forge();
    let s = project();
    let apps = [
        deployed("develop", URL, "develop", DEV, DEV),
        deployed("behind", URL, "", OLD, OLD),
    ];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    let r = pass
        .run_with(at("2026-12-03T11:05:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.forge_calls, 0, "between two polls, from the cache");
    assert_eq!(*s.writes.lock().unwrap(), 1, "no deployment, no write");
    let r = pass
        .run_with(at("2026-12-03T11:15:00Z"), Some((&apps, &settings)))
        .await;
    assert!(
        f.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| *c == &format!("head {IMAGE} develop"))
            .count()
            == 2,
        "read again at the next poll: {r:?}"
    );
    assert_eq!(*s.writes.lock().unwrap(), 1, "same answers, still no write");
}

/// §4.2, « Unknown »: the forge is down this pass; the state is unknown,
/// the ref found before is kept, no link.
#[tokio::test]
async fn an_unanswered_forge_is_unknown_and_keeps_the_previous_ref() {
    let f = deploy_forge();
    let s = project();
    let apps = [deployed("tag", URL, "v2.1.0", TAG, TAG)];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    f.repo
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Err(ForgeFailure::Down("timeout".into())));
    pass.run_with(at("2026-12-03T11:15:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    let t = facet(&st, "tag");
    assert_eq!(t.state, Some(DeployState::Unknown));
    assert_eq!((t.tracked_ref.as_deref(), t.pinned), (Some("v2.1.0"), true));
    assert_eq!(
        t.revision.as_deref(),
        Some(TAG),
        "Argo CD's, read this pass"
    );
    assert_eq!(t.compare_url, None);
}

/// T4: 4 tracked refs read per project and pass; two Applications on one
/// branch count once; the others are not comparable (`TooManyRefs`).
#[tokio::test]
async fn tracked_refs_are_bounded() {
    let f = deploy_forge();
    let s = project();
    let mut apps: Vec<ApplicationView> = (0..6)
        .map(|i| deployed(&format!("app-{i}"), URL, &format!("b{i}"), OLD, OLD))
        .collect();
    apps.push(deployed("app-0-again", URL, "b0", OLD, OLD));
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    let calls = f.calls.lock().unwrap().clone();
    let reads = calls
        .iter()
        .filter(|c| c.starts_with(&format!("head {IMAGE} ")))
        .count();
    assert_eq!(reads, 4, "{calls:?}");
    let st = status_of(&s, "weebodevimage");
    let too_many: Vec<&str> = st
        .facets
        .iter()
        .filter(|f| f.state_reason == Some(DeployStateReason::TooManyRefs))
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(too_many, ["app-4", "app-5"]);
    assert_eq!(
        facet(&st, "app-0-again").state_reason,
        None,
        "a ref already read costs nothing"
    );
}

/// T9 (branches): a `targetRevision` that is neither a commit nor a
/// `branch_ok` name never reaches the forge.
#[tokio::test]
async fn tracked_branch_must_be_branch_ok() {
    let f = deploy_forge();
    let s = project();
    let apps: Vec<ApplicationView> = ["%2e%2e/admin", "../other/repo", "a b", "x?ref=y", "/main"]
        .iter()
        .enumerate()
        .map(|(i, t)| deployed(&format!("app-{i}"), URL, t, OLD, OLD))
        .collect();
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    let calls = f.calls.lock().unwrap().clone();
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with(&format!("head {IMAGE} "))),
        "{calls:?}"
    );
    let st = status_of(&s, "weebodevimage");
    assert!(st.facets.iter().all(|f| {
        f.state == Some(DeployState::NotComparable)
            && f.state_reason == Some(DeployStateReason::RefInvalid)
            && f.compare_url.is_none()
    }));
}

/// T4: Applications of another repository, or labelled from a namespace
/// that may not say so, are not facets and leave the check alone, however
/// degraded and however many; the check sees every Application of the
/// project, the 32 kept or not.
#[tokio::test]
async fn foreign_degraded_apps_do_not_change_the_check() {
    let f = deploy_forge();
    let s = project();
    let mut apps: Vec<ApplicationView> = (0..40)
        .map(|i| deployed(&format!("own-{i:02}"), URL, "", MAIN, MAIN))
        .collect();
    for i in 0..10 {
        let mut other = deployed(
            &format!("foreign-{i}"),
            "https://github.com/x/y",
            "",
            OLD,
            OLD,
        );
        other.health = Some("Degraded".into());
        apps.push(other);
        let mut ws = app(&format!("ws-{i}"), "dev-ws-max", TARGET, "Degraded");
        ws.repo_urls = vec!["https://github.com/x/y".into()];
        apps.push(ws);
    }
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    let check = st.checks.iter().find(|c| c.name == "argocd").unwrap();
    assert_eq!(check.value, CheckValue::Ok);
    assert_eq!(st.facets.len(), catalog_api::MAX_FACETS);
    assert!(st.facets.iter().all(|f| f.name.starts_with("own-")));
    assert_eq!(
        st.facets_omitted,
        Some(FacetsOmitted {
            total: 8,
            up_to_date: 8
        })
    );

    // One of the project's own, past the 32 by name, degrades: the check
    // sees it, and the choice keeps it.
    apps[39].health = Some("Degraded".into());
    pass.run_with(at("2026-12-03T11:05:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    let check = st.checks.iter().find(|c| c.name == "argocd").unwrap();
    assert_eq!(check.value, CheckValue::Todo);
    assert_eq!(check.message, "own-39 is Synced/Degraded");
    assert!(st.facets.iter().any(|f| f.name == "own-39"));
}

/// §4.3: an old CRD (no `status.facetsOmitted`): no version nor state is
/// written, so no pass rewrites the object.
#[tokio::test]
async fn an_old_crd_gets_no_deployment_field() {
    let f = deploy_forge();
    let s = project();
    let apps: Vec<ApplicationView> = (0..40)
        .map(|i| deployed(&format!("own-{i:02}"), URL, "develop", OLD, OLD))
        .collect();
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_deployments(false);
    let r = pass
        .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.deployments, None);
    let st = status_of(&s, "weebodevimage");
    assert_eq!(st.facets.len(), catalog_api::MAX_FACETS);
    assert_eq!(st.facets_omitted, None);
    assert!(
        st.facets
            .iter()
            .all(|f| f.state.is_none() && f.revision.is_none() && f.tracked_ref.is_none())
    );
    let calls = f.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|c| c.contains("develop")), "{calls:?}");
}

/// RFC 0017 phase 2: an Application tied by its label, deploying the
/// project's chart at `version` (the history's) and `images`.
pub(super) fn by_chart(name: &str, version: &str, images: &[&str]) -> ApplicationView {
    let mut a = deployed(name, "ghcr.io/batleforc-org/charts", "0.4.0", OLD, OLD);
    a.sync = Some("OutOfSync".into());
    a.labels
        .insert(catalog_api::LABEL_COMPONENT.into(), TARGET.into());
    a.sources = vec![AppSource {
        repo_url: "ghcr.io/batleforc-org/charts".into(),
        target_revision: "0.4.0".into(),
        chart: Some("weebodevimage".into()),
        chart_version: Some(version.into()),
        ..AppSource::default()
    }];
    a.images = images.iter().map(|i| (*i).to_owned()).collect();
    a
}

/// The repository's first page, newest first, as GitHub lists it.
fn tag_page(full: bool) -> TagPage {
    TagPage {
        tags: ["v0.7.0", "v0.6.0", "v0.5.0", "v0.4.0", "v0.3.0", "v0.2.0"]
            .iter()
            .map(|t| ((*t).to_owned(), TAG.to_owned()))
            .collect(),
        full,
    }
}

/// §4.2, path 2 (§6.P.0, weebo-portail): the chart at `0.3.0` is
/// `v0.3.0 (chart)`, behind 4 stable tags, compared with the default
/// branch; one read of tags for the project, none for a project without
/// such an artefact.
#[tokio::test]
async fn the_artefact_path_finds_the_deployed_tag() {
    let f = deploy_forge();
    f.tags
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Ok(tag_page(false)));
    let s = project();
    let apps = [
        by_chart(
            "portal",
            "0.3.0",
            &[
                "ghcr.io/batleforc-org/weebodevimage:0.3.0",
                "ghcr.io/batleforc-org/weebodevimage-operator:0.3.0",
            ],
        ),
        by_chart("newest", "0.7.0", &[]),
        by_chart("lost", "0.0.1", &[]),
        by_chart("latest", "latest", &["ghcr.io/x/weebodevimage:latest"]),
    ];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass
        .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.beats, ["forgejo"], "{r:?}");
    let st = status_of(&s, "weebodevimage");

    let p = facet(&st, "portal");
    assert_eq!(p.via, Some(DeployVia::Chart));
    assert_eq!(
        p.deployed.as_ref().and_then(|d| d.tag.as_deref()),
        Some("v0.3.0")
    );
    assert_eq!(
        p.deployed.as_ref().and_then(|d| d.commit.as_deref()),
        Some(TAG)
    );
    assert_eq!(p.revision, None, "path 2 says no commit of the history");
    assert_eq!(
        p.state,
        Some(DeployState::Behind),
        "OutOfSync plays no part"
    );
    assert_eq!(p.newer_tags, ["v0.7.0", "v0.6.0", "v0.5.0", "v0.4.0"]);
    assert!(!p.mixed);
    assert_eq!(p.tracked_ref.as_deref(), Some("main"));
    assert_eq!(
        p.compare_url.as_deref(),
        Some(&*format!("{URL}/compare/v0.3.0...main"))
    );

    let n = facet(&st, "newest");
    assert_eq!(n.state, Some(DeployState::UpToDate));
    assert_eq!((n.compare_url.as_deref(), n.newer_tags.len()), (None, 0));

    let l = facet(&st, "lost");
    assert_eq!(
        (l.state, l.state_reason),
        (
            Some(DeployState::NotComparable),
            Some(DeployStateReason::TagNotFound)
        )
    );
    let n = facet(&st, "latest");
    assert_eq!(n.state_reason, Some(DeployStateReason::NotSemver));

    let calls = f.calls.lock().unwrap().clone();
    assert_eq!(
        calls.iter().filter(|c| c.starts_with("tags ")).count(),
        1,
        "one page per project and poll: {calls:?}"
    );
}

/// §4.3: a refused list is `TagsForbidden`, not a forge failure; a
/// project without an artefact of its own reads no tags.
#[tokio::test]
async fn a_refused_list_of_tags_is_said() {
    let f = deploy_forge();
    f.tags
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Err(ForgeFailure::Forbidden));
    let s = project();
    let apps = [by_chart("portal", "0.3.0", &[])];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass
        .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.beats, ["forgejo"], "{r:?}");
    let st = status_of(&s, "weebodevimage");
    assert_eq!(
        facet(&st, "portal").state_reason,
        Some(DeployStateReason::TagsForbidden)
    );

    // An Application of a foreign chart: no read of tags at all.
    let f = deploy_forge();
    let s = project();
    let mut foreign = by_chart("redis", "7.2.0", &["docker.io/library/redis:7.2.0"]);
    foreign.sources[0].chart = Some("redis".into());
    let apps = [foreign];
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    assert_eq!(
        facet(&st, "redis").state_reason,
        Some(DeployStateReason::NoProjectSource)
    );
    let calls = f.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|c| c.starts_with("tags ")), "{calls:?}");
}

/// T6: with path 2, two passes without a deployment still write once; the
/// tags are read once per poll, kept between two; an unanswered forge is
/// « état inconnu » with the version found before.
#[tokio::test]
async fn two_passes_write_once_with_tags() {
    let f = deploy_forge();
    f.tags
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Ok(tag_page(true)));
    let s = project();
    let apps = [
        by_chart("portal", "0.3.0", &[]),
        deployed("develop", URL, "develop", DEV, DEV),
    ];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    let r = pass
        .run_with(at("2026-12-03T11:05:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.forge_calls, 0, "between two polls, from the cache");
    pass.run_with(at("2026-12-03T11:15:00Z"), Some((&apps, &settings)))
        .await;
    let tags = |f: &FakeForge| {
        f.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.starts_with("tags "))
            .count()
    };
    assert_eq!(tags(&f), 2, "read again at the next poll");
    assert_eq!(*s.writes.lock().unwrap(), 1, "same answers, no write");

    f.repo
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Err(ForgeFailure::Down("timeout".into())));
    pass.run_with(at("2026-12-03T11:30:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    let p = facet(&st, "portal");
    assert_eq!(p.state, Some(DeployState::Unknown));
    assert_eq!(p.state_reason, None);
    assert_eq!(p.via, Some(DeployVia::Chart));
    assert_eq!(
        p.deployed.as_ref().and_then(|d| d.tag.as_deref()),
        Some("v0.3.0"),
        "the version found before"
    );
    assert_eq!(p.compare_url, None);
}
