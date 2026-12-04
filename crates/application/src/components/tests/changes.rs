//! RFC 0017 phase 3 in the pass: « Ce qui a changé » from `CHANGELOG.md`
//! at each deployed commit (then at the head of its ref), the release of
//! the tag at path 2, the caches (T6) and the public copy (T2).

use catalog_api::{Change, ChangeSource, DeployVia, Visibility, reason::CHANGELOG_UNREADABLE};

use super::deploy::{
    DEV, MAIN, OLD, TAG, URL, by_chart, deploy_forge, deployed, project, web_entry,
};
use super::interfaces::{ops, with_operations};
use super::*;

const AT_OLD: &str = "# Changelog\n\n- - -\n## [v0.6.0](https://x/compare/a..v0.6.0) - 2026-11-30\n#### Features\n- (**catalog**) technologies - ([1e313a5](https://x/commit/1e313a5)) - Max\n\n- - -\n\n## [v0.5.0](https://x/compare/b..v0.5.0) - 2026-11-29\n- older\n";
const AT_MAIN: &str = "# Changelog\n\n## Unreleased\n- soon\n\n## [v0.7.0](https://x/compare/c..v0.7.0) - 2026-11-30\n- (**auth**) come back\n\n- - -\n## [v0.6.0](https://x/compare/a..v0.6.0) - 2026-11-30\n- technologies\n\n## [v0.5.0](https://x/compare/b..v0.5.0) - 2026-11-29\n- older\n";
const OWN: (&str, &str) = ("team-weebo", "component.weebodevimage");
const COPY: (&str, &str) = ("catalog-public", "component.team-weebo.weebodevimage");

fn changelog_at(f: &FakeForge, commit: &str, text: &str) {
    f.repo_files.lock().unwrap().insert(
        format!("{IMAGE} CHANGELOG.md @{commit}"),
        Ok(FileRead::Found(text.as_bytes().to_vec())),
    );
}

fn ops_of(s: &Store, (ns, name): (&str, &str)) -> Option<CatalogOperationsStatus> {
    s.operations
        .lock()
        .unwrap()
        .get(&(ns.to_owned(), name.to_owned()))
        .map(|o| o.status.clone())
}

fn reads(f: &FakeForge, commit: &str) -> usize {
    let call = format!("repo_file {IMAGE} CHANGELOG.md @{commit}");
    f.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| **c == call)
        .count()
}

fn titles(c: &Change) -> Vec<&str> {
    c.pending.iter().map(|s| s.title.as_str()).collect()
}

fn pass<'a>(s: &'a Store, f: &'a FakeForge) -> ComponentPass<&'a Store, &'a FakeForge, NoMirrors> {
    ComponentPass::new(s, vec![web_entry(f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()))
}

/// §4.2, path 1 (§4.5 « Contient »): two Applications on one commit make
/// one change; its first section, the sections of the head absent there
/// (`Unreleased` counts), the compare link even when up to date. T6: each
/// commit's file read once, kept across polls; two passes write once.
#[tokio::test]
async fn changelog_read_once_per_commit() {
    let f = deploy_forge();
    changelog_at(&f, OLD, AT_OLD);
    changelog_at(&f, MAIN, AT_MAIN);
    let s = project();
    let apps = [
        deployed("a", URL, "", OLD, MAIN),
        deployed("b", URL, "", OLD, MAIN),
    ];
    let settings = argo();
    let mut p = pass(&s, &f);
    let r = p
        .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    assert_eq!(r.changelog_reads, [("read", 2)].into());
    let st = ops_of(&s, OWN).unwrap();
    let [c] = st.changes.as_slice() else {
        panic!("{st:?}")
    };
    assert_eq!(c.applications, ["a", "b"]);
    assert_eq!(
        (c.via, c.source, c.commit.as_str()),
        (DeployVia::Commit, Some(ChangeSource::Changelog), OLD)
    );
    let d = c.deployed.as_ref().unwrap();
    assert_eq!(d.title, "v0.6.0 - 2026-11-30");
    assert_eq!(
        d.body,
        "Features\n- (catalog) technologies - (1e313a5) - Max"
    );
    assert_eq!(titles(c), ["Unreleased", "v0.7.0 - 2026-11-30"]);
    assert!(!c.pending_truncated);
    assert_eq!(c.tracked_ref.as_deref(), Some("main"));
    assert_eq!(
        c.compare_url.as_deref(),
        Some(&*format!("{URL}/compare/{OLD}...main")),
        "kept though the Applications are up to date"
    );
    assert!(st.change_conditions.is_empty());

    let r = p
        .run_with(at("2026-12-03T11:05:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.changelog_reads, [("cached", 2)].into());
    p.run_with(at("2026-12-03T11:15:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!((reads(&f, OLD), reads(&f, MAIN)), (1, 1));
    assert_eq!(
        *s.operations_writes.lock().unwrap(),
        1,
        "two_passes_write_once"
    );
    assert_eq!(*s.writes.lock().unwrap(), 1);
}

/// T6: a pass keeps only the files of the commits it used; a commit
/// deployed again is read again.
#[tokio::test]
async fn changelog_cache_keeps_only_current_commits() {
    let f = deploy_forge();
    changelog_at(&f, OLD, AT_OLD);
    changelog_at(&f, DEV, AT_OLD);
    changelog_at(&f, MAIN, AT_MAIN);
    let s = project();
    let settings = argo();
    let mut p = pass(&s, &f);
    let on = |commit: &str| [deployed("a", URL, "", commit, MAIN)];
    p.run_with(at("2026-12-03T11:00:00Z"), Some((&on(OLD), &settings)))
        .await;
    p.run_with(at("2026-12-03T11:05:00Z"), Some((&on(DEV), &settings)))
        .await;
    let kept: Vec<String> = p.forges[0]
        .changelogs
        .keys()
        .map(|(_, c)| c.clone())
        .collect();
    assert_eq!(kept, [MAIN, DEV].map(str::to_owned));
    p.run_with(at("2026-12-03T11:10:00Z"), Some((&on(OLD), &settings)))
        .await;
    assert_eq!((reads(&f, OLD), reads(&f, DEV), reads(&f, MAIN)), (2, 1, 1));
}

/// A pass without the Applications (Argo CD unread) judges nothing: the
/// deployment caches stay, the next pass reads nothing again.
#[tokio::test]
async fn caches_kept_while_argocd_unread() {
    let f = deploy_forge();
    changelog_at(&f, OLD, AT_OLD);
    changelog_at(&f, MAIN, AT_MAIN);
    let s = project();
    let settings = argo();
    let apps = [deployed("a", URL, "", OLD, MAIN)];
    let mut p = pass(&s, &f);
    p.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    p.run_with(at("2026-12-03T11:05:00Z"), None).await;
    let r = p
        .run_with(at("2026-12-03T11:10:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(r.changelog_reads, [("cached", 2)].into());
    assert_eq!((reads(&f, OLD), reads(&f, MAIN)), (1, 1));
}

/// §4.2, path 2: the section naming the deployed tag, not the first;
/// without `CHANGELOG.md` at its commit, the release of the tag, cleaned,
/// read once. Path 1 without a file: no source, no release asked
/// (weebo-si), the compare link kept.
#[tokio::test]
async fn release_at_path_2_and_nothing_at_path_1() {
    let settings = argo();
    let page = TagPage {
        tags: vec![("v0.6.0".into(), TAG.into())],
        full: false,
    };

    let f = deploy_forge();
    f.tags
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Ok(page.clone()));
    changelog_at(&f, TAG, AT_MAIN);
    let s = project();
    pass(&s, &f)
        .run_with(
            at("2026-12-03T11:00:00Z"),
            Some((&[by_chart("portal", "0.6.0", &[])], &settings)),
        )
        .await;
    let c = &ops_of(&s, OWN).unwrap().changes[0];
    assert_eq!(
        (c.via, c.source),
        (DeployVia::Chart, Some(ChangeSource::Changelog))
    );
    assert_eq!(c.deployed.as_ref().unwrap().title, "v0.6.0 - 2026-11-30");
    assert_eq!(c.commit, TAG);

    let f = deploy_forge();
    f.tags.lock().unwrap().insert(IMAGE.into(), Ok(page));
    f.releases.lock().unwrap().insert(
        format!("{IMAGE} v0.6.0"),
        Ok(Some(
            "**Fixed** [the bug](https://e.example)\r\n\u{1b}[1m bold\u{202e}".into(),
        )),
    );
    let s = project();
    let apps = [by_chart("portal", "0.6.0", &[])];
    let mut p = pass(&s, &f);
    p.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    p.run_with(at("2026-12-03T11:05:00Z"), Some((&apps, &settings)))
        .await;
    let c = &ops_of(&s, OWN).unwrap().changes[0];
    assert_eq!(c.source, Some(ChangeSource::Release));
    let d = c.deployed.as_ref().unwrap();
    assert_eq!(
        (d.title.as_str(), d.body.as_str()),
        ("v0.6.0", "Fixed the bug\n[1m bold")
    );
    assert!(c.pending.is_empty());
    let asked = f
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.starts_with("release "))
        .count();
    assert_eq!(asked, 1, "once per (repository, tag, commit)");

    let f = deploy_forge();
    let s = project();
    pass(&s, &f)
        .run_with(
            at("2026-12-03T11:00:00Z"),
            Some((&[deployed("forgejo", URL, "develop", OLD, DEV)], &settings)),
        )
        .await;
    let c = &ops_of(&s, OWN).unwrap().changes[0];
    assert_eq!((c.source, c.deployed.as_ref()), (None, None));
    assert_eq!(
        c.compare_url.as_deref(),
        Some(&*format!("{URL}/compare/{OLD}...develop"))
    );
    assert!(
        !f.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("release "))
    );
}

/// §4.3: a file too large, binary or not UTF-8 gives no change and a
/// `ChangelogUnreadable` condition; `changelog = false` reads nothing and
/// takes the changes written before away.
#[tokio::test]
async fn unreadable_and_off() {
    let settings = argo();
    let apps = [deployed("a", URL, "", OLD, OLD)];
    for file in [FileRead::TooLarge, FileRead::Found(vec![b'#', 0xff, 0xfe])] {
        let f = deploy_forge();
        f.repo_files
            .lock()
            .unwrap()
            .insert(format!("{IMAGE} CHANGELOG.md @{OLD}"), Ok(file));
        let s = project();
        let r = pass(&s, &f)
            .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
            .await;
        assert_eq!(r.changelog_reads, [("unreadable", 1)].into());
        let st = ops_of(&s, OWN).unwrap();
        assert!(st.changes.is_empty());
        assert_eq!(st.change_conditions[0].type_, CHANGELOG_UNREADABLE);
    }

    let f = deploy_forge();
    changelog_at(&f, OLD, AT_OLD);
    let s = project();
    pass(&s, &f)
        .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(ops_of(&s, OWN).unwrap().changes.len(), 1);
    let calls = f.calls.lock().unwrap().len();
    let mut off = ComponentPass::new(&s, vec![web_entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(OperationsSettings {
            changelog: false,
            ..ops()
        }));
    off.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert!(ops_of(&s, OWN).unwrap().changes.is_empty());
    assert!(
        !f.calls.lock().unwrap()[calls..]
            .iter()
            .any(|c| c.contains("CHANGELOG.md") || c.starts_with("release ")),
    );
}

/// T2 at `public_copy`: the copy carries only `public_changes`, never
/// the changes of the team's object nor their conditions.
#[test]
fn private_changelog_never_public() {
    let change = Change {
        applications: vec!["a".into()],
        source: Some(ChangeSource::Changelog),
        via: DeployVia::Commit,
        commit: OLD.into(),
        tracked_ref: None,
        compare_url: None,
        deployed: None,
        pending: Vec::new(),
        pending_truncated: false,
    };
    let mut want = OperationsWant {
        namespace: "team-weebo".into(),
        name: "component.weebodevimage".into(),
        target: TabTarget {
            kind: catalog_api::TargetKind::Component,
            namespace: "team-weebo".into(),
            name: "weebodevimage".into(),
        },
        status: CatalogOperationsStatus {
            changes: vec![change.clone()],
            change_conditions: vec![Condition::default()],
            ..CatalogOperationsStatus::default()
        },
        owner: None,
        public_changes: Vec::new(),
    };
    let copy = crate::components::operations::public_copy(&want, &ops()).unwrap();
    assert!(copy.status.changes.is_empty() && copy.status.change_conditions.is_empty());
    want.public_changes = vec![change];
    let copy = crate::components::operations::public_copy(&want, &ops()).unwrap();
    assert_eq!(copy.status.changes, want.status.changes);
    assert!(copy.status.change_conditions.is_empty() && copy.public_changes.is_empty());
}

fn public_project() -> Store {
    let mut c = with_operations(
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        Some(Visibility::Public),
        &[],
    );
    c.spec.visibility = Visibility::Public;
    store(vec![c])
}

/// T2 in the pass: a public project whose repository the forge says
/// private: its copy has no `changes`; its own object has them. A public
/// repository: the copy has them.
#[tokio::test]
async fn a_private_repository_keeps_its_changes_out_of_the_copy() {
    let settings = argo();
    let apps = [deployed("a", URL, "", OLD, OLD)];
    for private in [true, false] {
        let f = deploy_forge();
        f.repo.lock().unwrap().insert(
            IMAGE.into(),
            Ok(RepoMeta {
                url: Some(URL.into()),
                private,
                ..meta()
            }),
        );
        changelog_at(&f, OLD, AT_OLD);
        let s = public_project();
        pass(&s, &f)
            .run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
            .await;
        assert_eq!(ops_of(&s, OWN).unwrap().changes.len(), 1);
        let copy = ops_of(&s, COPY).unwrap();
        assert_eq!(
            copy.changes.len(),
            usize::from(!private),
            "private: {private}"
        );
    }
}

/// T2: a forge that does not answer keeps the changes in the team's
/// object (the previous value) but takes them out of the copy: the
/// visibility was not read this pass.
#[tokio::test]
async fn unknown_or_kept_visibility_drops_changes() {
    let settings = argo();
    let apps = [deployed("a", URL, "", OLD, OLD)];
    let f = deploy_forge();
    changelog_at(&f, OLD, AT_OLD);
    let s = public_project();
    let mut p = pass(&s, &f);
    p.run_with(at("2026-12-03T11:00:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(ops_of(&s, COPY).unwrap().changes.len(), 1);
    f.repo
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Err(ForgeFailure::Down("timeout".into())));
    p.run_with(at("2026-12-03T11:15:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(
        ops_of(&s, OWN).unwrap().changes.len(),
        1,
        "the previous value"
    );
    assert!(ops_of(&s, COPY).is_none_or(|c| c.changes.is_empty()));
}
