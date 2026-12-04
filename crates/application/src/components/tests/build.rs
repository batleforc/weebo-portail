//! RFC 0008 phase 3 in the pass: the statuses of the head commit, `ci` and
//! `lint` in a `CatalogBuild` and never in the `Component`, the rights of
//! `tabs.build`, the Build of the bricks, and the sweep.

use catalog_api::{CheckValue, CommitStatus, LABEL_OWNER, StatusState, TabSpec};

use super::*;

fn settings(platform: &[&str]) -> BuildSettings {
    BuildSettings {
        lint_contexts: vec!["lint".into(), "clippy".into()],
        public_namespace: "catalog-public".into(),
        unclaimed_namespace: "catalog-unclaimed".into(),
        platform_namespace: "catalog-platform".into(),
        platform_projects: platform.iter().map(|p| (*p).to_owned()).collect(),
    }
}

fn st(name: &str, state: StatusState) -> CommitStatus {
    CommitStatus {
        name: name.into(),
        state,
        lint: false,
        date: None,
        link: Some(format!("https://git.weebo.poc/run/{name}")),
    }
}

fn failing(f: &FakeForge) {
    f.statuses.lock().unwrap().insert(
        IMAGE.into(),
        Ok(vec![
            st("build", StatusState::Failure),
            st("clippy", StatusState::Success),
        ]),
    );
}

fn build_of(s: &Store, ns: &str, name: &str) -> Option<BuildWant> {
    s.builds
        .lock()
        .unwrap()
        .get(&(ns.to_owned(), name.to_owned()))
        .cloned()
}

fn with_tab(mut c: ComponentView, visibility: Option<Visibility>, with: &[&str]) -> ComponentView {
    c.spec.tabs = [(
        "build".to_owned(),
        TabSpec {
            visibility,
            shared_with: with.iter().map(|s| (*s).to_owned()).collect(),
        },
    )]
    .into();
    c
}

/// T1, §6.P.3, §6.P.7, §6.P.13: the statuses and `ci`/`lint` land in
/// `component.<name>`, never in the `Component`; two identical passes
/// write it once.
#[tokio::test]
async fn build_checks_live_in_the_catalog_build_only() {
    let f = forge();
    failing(&f);
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&[])));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert!(r.errors.is_empty(), "{r:?}");
    assert!(
        f.calls
            .lock()
            .unwrap()
            .contains(&format!("statuses {IMAGE} @a1b2c3d"))
    );
    let b = build_of(&s, "team-weebo", "component.weebodevimage").unwrap();
    assert_eq!(
        b.owner,
        Some(("weebodevimage".into(), "uid-weebodevimage".into()))
    );
    assert_eq!((b.status.failed, b.status.pending), (Some(1), Some(0)));
    let checks: Vec<(&str, CheckValue)> = b
        .status
        .checks
        .iter()
        .map(|c| (c.name.as_str(), c.value))
        .collect();
    assert_eq!(checks, [("ci", CheckValue::Todo), ("lint", CheckValue::Ok)]);
    assert!(b.status.statuses[1].lint);
    // T1: nothing of the Build in the Component, whoever reads it.
    let component = format!("{:?}", s.components.lock().unwrap()[0].status);
    for word in ["clippy", "\"ci\"", "\"lint\"", "git.weebo.poc/run"] {
        assert!(!component.contains(word), "{word} in {component}");
    }
    assert_eq!(*s.build_writes.lock().unwrap(), 1);
    // Between two polls: no call, no write; at the next poll the statuses
    // are read again (they change while the commit does not), no write.
    let r = pass.run(at("2026-11-29T21:10:00Z")).await;
    assert_eq!(r.forge_calls, 0);
    pass.run(at("2026-11-29T21:15:00Z")).await;
    assert_eq!(*s.build_writes.lock().unwrap(), 1);
    // The CI turns green: written once more.
    f.statuses
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Ok(vec![st("build", StatusState::Success)]));
    pass.run(at("2026-11-29T21:30:00Z")).await;
    let b = build_of(&s, "team-weebo", "component.weebodevimage").unwrap();
    assert_eq!(b.status.checks[0].value, CheckValue::Ok);
    assert_eq!(*s.build_writes.lock().unwrap(), 2);
}

/// RFC 0008 §4.5: a refusal of the forge is `ForgePermissionMissing`, not
/// a project without CI; a project without status has no `ci` line.
#[tokio::test]
async fn a_refusal_says_so_and_no_status_means_no_line() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&[])));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let b = build_of(&s, "team-weebo", "component.weebodevimage").unwrap();
    assert!(b.status.checks.is_empty() && b.status.conditions.is_empty());
    f.statuses
        .lock()
        .unwrap()
        .insert(IMAGE.into(), Err(ForgeFailure::Forbidden));
    pass.run(at("2026-11-29T21:15:00Z")).await;
    let b = build_of(&s, "team-weebo", "component.weebodevimage").unwrap();
    assert_eq!(
        b.status.conditions[0].type_,
        reason::FORGE_PERMISSION_MISSING
    );
    assert!(b.status.statuses.is_empty() && b.status.checks.is_empty());
    // A forge that does not answer keeps the last Build.
    f.statuses.lock().unwrap().insert(
        IMAGE.into(),
        Err(ForgeFailure::Unreachable("HTTP 502".into())),
    );
    let r = pass.run(at("2026-11-29T21:30:00Z")).await;
    assert!(r.errors.iter().any(|e| e.contains("HTTP 502")), "{r:?}");
    let kept = build_of(&s, "team-weebo", "component.weebodevimage").unwrap();
    assert_eq!(kept.status, b.status);
}

fn shares(s: &Store) -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let g = s.grants.lock().unwrap().get("team-weebo").cloned().unwrap();
    (
        g.build_readers,
        g.build_shares
            .into_iter()
            .map(|sh| (sh.component, sh.subjects))
            .collect(),
    )
}

/// T2, §6.P.5: the team reads its Builds; `tabs.build.sharedWith` adds a
/// team only if it reads the project, otherwise `TabWiderThanProject` and
/// nothing; removing the setting removes the right.
#[tokio::test]
async fn build_rights_follow_the_tab_never_wider_than_the_project() {
    let f = forge();
    failing(&f);
    let s = store(vec![with_tab(
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        Some(Visibility::Team),
        &["mobile"],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&[])));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let (readers, shared) = shares(&s);
    assert_eq!(readers, ["labsso:max@weebo.internal"]);
    assert!(shared.is_empty(), "mobile cannot read the project");
    let warning = status_of(&s, "weebodevimage")
        .conditions
        .into_iter()
        .find(|c| c.type_ == reason::TAB_WIDER_THAN_PROJECT)
        .unwrap();
    assert!(warning.message.contains("\"mobile\""), "{warning:?}");
    assert_eq!(
        status_of(&s, "weebodevimage").ready().unwrap().status,
        "True"
    );

    // The project is shared with mobile: its members read the Build by name.
    s.components.lock().unwrap()[0].spec.shared_with = vec!["mobile".into()];
    pass.run(at("2026-11-29T21:15:00Z")).await;
    let (_, shared) = shares(&s);
    assert_eq!(
        shared,
        [(
            "weebodevimage".to_owned(),
            vec!["labsso:m@weebo.internal".to_owned()]
        )]
    );
    assert!(
        !status_of(&s, "weebodevimage")
            .conditions
            .iter()
            .any(|c| c.type_ == reason::TAB_WIDER_THAN_PROJECT)
    );
    // Shared with the project only, not its Build: no Build right.
    s.components.lock().unwrap()[0].spec.tabs.clear();
    pass.run(at("2026-11-29T21:30:00Z")).await;
    assert!(shares(&s).1.is_empty());
}

/// T3: `tabs` in a `Component` whose repository does not confirm the
/// team: no object, no right, and no status call.
#[tokio::test]
async fn tabs_of_an_unconfirmed_project_give_nothing() {
    let f = forge();
    failing(&f);
    let s = store(vec![with_tab(
        component("team-mobile", "stolen", &[IMAGE], &["weebo"]),
        None,
        &["weebo"],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&[])));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(reason_of(&s, "stolen"), reason::OWNER_NOT_CONFIRMED);
    assert!(s.builds.lock().unwrap().is_empty());
    let g = s
        .grants
        .lock()
        .unwrap()
        .get("team-mobile")
        .cloned()
        .unwrap();
    assert!(g.build_shares.is_empty());
    assert!(
        !f.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("statuses"))
    );
}

/// R3, §6.1: a public tab of a public project is copied to
/// `catalog-public/component.<namespace>.<name>`; back to Team, swept.
#[tokio::test]
async fn a_public_tab_is_copied_then_swept() {
    let f = forge();
    failing(&f);
    let mut c = with_tab(
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        Some(Visibility::Public),
        &[],
    );
    c.spec.visibility = Visibility::Public;
    let s = store(vec![c]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&[])));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let copy = build_of(&s, "catalog-public", "component.team-weebo.weebodevimage").unwrap();
    assert_eq!(copy.owner, None);
    assert_eq!(copy.target.name, "weebodevimage");
    assert_eq!(copy.status.failed, Some(1));
    s.components.lock().unwrap()[0].spec.tabs.clear();
    pass.run(at("2026-11-29T21:15:00Z")).await;
    assert!(build_of(&s, "catalog-public", "component.team-weebo.weebodevimage").is_none());
    assert!(build_of(&s, "team-weebo", "component.weebodevimage").is_some());
}

/// §6.P.15, §6.6: the feature off, then a pass: no CatalogBuild left and
/// no Build right.
#[tokio::test]
async fn the_feature_off_sweeps_every_build_and_right() {
    let f = forge();
    failing(&f);
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &["mobile"],
    )]);
    let mut on = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&[])));
    on.run(at("2026-11-29T21:00:00Z")).await;
    assert!(!s.builds.lock().unwrap().is_empty());
    assert!(!shares(&s).0.is_empty());
    let mut off = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    off.run(at("2026-11-29T22:00:00Z")).await;
    assert!(s.builds.lock().unwrap().is_empty());
    assert_eq!(shares(&s), (Vec::new(), Vec::new()));
    // Its checks never were the Component's either.
    assert!(
        !status_of(&s, "weebodevimage")
            .checks
            .iter()
            .any(|c| c.name == "ci")
    );
}

fn brick(name: &str, labels: &[(&str, &str)], repo: &str, project: &str) -> ApplicationView {
    ApplicationView {
        destination_namespace: None,
        name: name.into(),
        namespace: "argocd".into(),
        repo_urls: vec![repo.into()],
        project: Some(project.into()),
        labels: labels
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        annotations: Default::default(),
        sync: None,
        health: None,
        sources: Vec::new(),
        deployed_at: None,
        images: Vec::new(),
    }
}

/// T14, §6.P.14, decision V1: an Application labelled for `mobile` whose
/// repository's descriptor names `weebo` gives no CatalogBuild in
/// `team-mobile`, no status call, and `OwnerNotConfirmed` on its brick;
/// one labelled for `weebo` gets its Build in `team-weebo`; a global brick
/// needs a platform AppProject.
/// The Applications could not be listed: the bricks' Builds were not
/// computed this pass, and none is deleted for it.
#[tokio::test]
async fn a_failed_applications_list_keeps_the_bricks_builds() {
    const LOWER: &str = "batleforc-org/weebodevimage";
    let mut f = forge();
    f.files.insert(LOWER.into(), owner("weebo"));
    f.repo.lock().unwrap().insert(LOWER.into(), Ok(meta()));
    f.statuses
        .lock()
        .unwrap()
        .insert(LOWER.into(), Ok(vec![st("build", StatusState::Failure)]));
    let s = store(Vec::new());
    let repo = "https://git.weebo.poc/batleforc-org/WeeboDevImage.git";
    let apps = [brick("image", &[(LABEL_OWNER, "weebo")], repo, "dev")];
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&["infra"])));
    pass.run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &argo())))
        .await;
    assert_eq!(s.builds.lock().unwrap().len(), 1);
    pass.run_with(at("2026-11-29T21:10:00Z"), None).await;
    assert_eq!(s.builds.lock().unwrap().len(), 1);
    // Listed again, without the brick: its Build goes.
    pass.run_with(at("2026-11-29T21:20:00Z"), Some((&[], &argo())))
        .await;
    assert!(s.builds.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_brick_has_a_build_only_once_its_repository_confirms() {
    // A clone URL is read in lower case (RFC 0007 §4.2): the forge answers
    // whatever the case, as Forgejo does.
    const LOWER: &str = "batleforc-org/weebodevimage";
    let mut f = forge();
    f.files.insert(LOWER.into(), owner("weebo"));
    f.repo.lock().unwrap().insert(LOWER.into(), Ok(meta()));
    f.statuses
        .lock()
        .unwrap()
        .insert(LOWER.into(), Ok(vec![st("build", StatusState::Failure)]));
    let s = store(Vec::new());
    s.resources
        .lock()
        .unwrap()
        .insert("spoof".into(), ResourceStatus::default());
    let repo = "https://git.weebo.poc/batleforc-org/WeeboDevImage.git";
    let apps = [
        brick("spoof", &[(LABEL_OWNER, "mobile")], repo, "dev"),
        brick("image", &[(LABEL_OWNER, "weebo")], repo, "dev"),
        brick("global-dev", &[], repo, "dev"),
    ];
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(settings(&["infra"])));
    let r = pass
        .run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    let builds: Vec<(String, String)> = s.builds.lock().unwrap().keys().cloned().collect();
    assert_eq!(
        builds,
        [("team-weebo".to_owned(), "resource.image".to_owned())]
    );
    let warning = s.resources.lock().unwrap()["spoof"].conditions[0].clone();
    assert_eq!(warning.type_, reason::OWNER_NOT_CONFIRMED);
    // One status call: the confirmed brick's, never the spoof's (same
    // repository, read once per poll and commit).
    let calls = f.calls.lock().unwrap().clone();
    assert_eq!(
        calls.iter().filter(|c| c.starts_with("statuses")).count(),
        1,
        "{calls:?}"
    );

    // Now in a platform AppProject: a Build in catalog-platform.
    let apps = [brick("global", &[], repo, "infra")];
    pass.run_with(at("2026-11-29T21:15:00Z"), Some((&apps, &argo())))
        .await;
    let builds: Vec<(String, String)> = s.builds.lock().unwrap().keys().cloned().collect();
    assert_eq!(
        builds,
        [("catalog-platform".to_owned(), "resource.global".to_owned())]
    );
    let b = build_of(&s, "catalog-platform", "resource.global").unwrap();
    assert_eq!(b.target.namespace, "catalog-unclaimed");
    assert_eq!(b.status.checks[0].name, "ci");
}
