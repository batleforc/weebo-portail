//! RFC 0018 in the pass: the links of the Exploitation tab, filled with
//! what the operator knows of each project or brick, written on change
//! only; the team's contact copied next to `status.team`; the `runbook`
//! check.

use catalog_api::{LABEL_OWNER, OperationsLink};

use super::interfaces::{ops, with_operations};
use super::*;

fn links(templates: &[(&str, &str)]) -> OperationsSettings {
    OperationsSettings {
        links: templates
            .iter()
            .map(|(t, u)| ((*t).to_owned(), (*u).to_owned()))
            .collect(),
        ..ops()
    }
}

fn operations_of(s: &Store, ns: &str, name: &str) -> CatalogOperationsStatus {
    s.operations.lock().unwrap()[&(ns.to_owned(), name.to_owned())]
        .status
        .clone()
}

fn link(title: &str, url: &str) -> OperationsLink {
    OperationsLink {
        title: title.into(),
        url: url.into(),
    }
}

/// §6.P.1 (equivalent): each variable of a project is filled; a link whose
/// variable is absent (`{system}`: not declared) is dropped; `{argocdApp}`
/// only with exactly one Application; two identical passes write once.
#[tokio::test]
async fn project_links_are_filled_and_written_once() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let settings = links(&[
        (
            "Supervision",
            "https://cs.weebo.poc/search?service={component}",
        ),
        (
            "Grafana",
            "https://g.weebo.poc/d/app?ns={namespace}&t={team}",
        ),
        ("Système", "https://g.weebo.poc/s/{system}"),
        (
            "Argo CD",
            "https://argo.weebo.poc/applications/argocd/{argocdApp}",
        ),
        ("Dépôt", "https://tool.weebo.poc/r/{repo}"),
        ("Global", "https://g.weebo.poc/d/global"),
    ]);
    let apps = [app(
        "weebodevimage-prod",
        "argocd",
        "team-weebo.weebodevimage",
        "Healthy",
    )];
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(settings));
    let r = pass
        .run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    let st = operations_of(&s, "team-weebo", "component.weebodevimage");
    assert_eq!(
        st.links,
        [
            link(
                "Supervision",
                "https://cs.weebo.poc/search?service=weebodevimage"
            ),
            link("Grafana", "https://g.weebo.poc/d/app?ns=team-weebo&t=weebo"),
            link(
                "Argo CD",
                "https://argo.weebo.poc/applications/argocd/weebodevimage-prod"
            ),
            link(
                "Dépôt",
                "https://tool.weebo.poc/r/batleforc-org%2FWeeboDevImage"
            ),
            link("Global", "https://g.weebo.poc/d/global"),
        ]
    );
    // §4.4: the 0.8 series still reads the first link there.
    assert_eq!(
        st.dashboard_url.as_deref(),
        Some("https://cs.weebo.poc/search?service=weebodevimage")
    );
    assert_eq!(*s.operations_writes.lock().unwrap(), 1);
    pass.run_with(at("2026-11-29T21:05:00Z"), Some((&apps, &argo())))
        .await;
    assert_eq!(
        *s.operations_writes.lock().unwrap(),
        1,
        "same links, no write"
    );

    // Two Applications: `{argocdApp}` is ambiguous, its link goes.
    let two = [
        apps[0].clone(),
        app(
            "weebodevimage-dev",
            "argocd",
            "team-weebo.weebodevimage",
            "Healthy",
        ),
    ];
    pass.run_with(at("2026-11-29T21:10:00Z"), Some((&two, &argo())))
        .await;
    let st = operations_of(&s, "team-weebo", "component.weebodevimage");
    assert!(st.links.iter().all(|l| l.title != "Argo CD"));
}

/// §6.P.2: a brick has neither `{namespace}` nor `{team}`; `{argocdApp}`
/// leads to its own Application.
#[tokio::test]
async fn a_brick_has_neither_namespace_nor_team() {
    const LOWER: &str = "batleforc-org/weebodevimage";
    let mut f = forge();
    f.files.insert(LOWER.into(), owner("weebo"));
    f.repo.lock().unwrap().insert(LOWER.into(), Ok(meta()));
    let s = store(Vec::new());
    let repo = "https://git.weebo.poc/batleforc-org/WeeboDevImage.git";
    let apps = [ApplicationView {
        destination_namespace: None,
        name: "image".into(),
        namespace: "argocd".into(),
        repo_urls: vec![repo.into()],
        project: Some("dev".into()),
        labels: [(LABEL_OWNER.to_owned(), "weebo".to_owned())].into(),
        annotations: Default::default(),
        sync: None,
        health: None,
        sources: Vec::new(),
        deployed_at: None,
        images: Vec::new(),
    }];
    let settings = links(&[
        (
            "Supervision",
            "https://cs.weebo.poc/search?service={component}",
        ),
        ("Grafana", "https://g.weebo.poc/d/app?ns={namespace}"),
        ("Team", "https://g.weebo.poc/t/{team}"),
        (
            "Argo CD",
            "https://argo.weebo.poc/applications/argocd/{argocdApp}",
        ),
    ]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_build(Some(BuildSettings {
            lint_contexts: vec!["lint".into()],
            public_namespace: "catalog-public".into(),
            unclaimed_namespace: "catalog-unclaimed".into(),
            platform_namespace: "catalog-platform".into(),
            platform_projects: vec!["infra".into()],
        }))
        .with_operations(Some(settings));
    let r = pass
        .run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    let st = operations_of(&s, "team-weebo", "resource.image");
    assert_eq!(
        st.links,
        [
            link("Supervision", "https://cs.weebo.poc/search?service=image"),
            link(
                "Argo CD",
                "https://argo.weebo.poc/applications/argocd/image"
            ),
        ]
    );
}

/// The public copy of a public tab carries the same links.
#[tokio::test]
async fn the_public_copy_carries_the_links() {
    let f = forge();
    let mut c = with_operations(
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        Some(Visibility::Public),
        &[],
    );
    c.spec.visibility = Visibility::Public;
    let s = store(vec![c]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let own = operations_of(&s, "team-weebo", "component.weebodevimage");
    let copy = operations_of(&s, "catalog-public", "component.team-weebo.weebodevimage");
    assert_eq!(own.links.len(), 1);
    assert_eq!(copy.links, own.links);
}

/// §10.2: a CRD without `status.links` gets the status of before, and no
/// rewrite at every pass (the apiserver would prune the field).
#[tokio::test]
async fn an_old_crd_gets_no_links_and_no_rewrite_loop() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(OperationsSettings {
            crd_links: false,
            ..ops()
        }));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    pass.run(at("2026-11-29T21:05:00Z")).await;
    let st = operations_of(&s, "team-weebo", "component.weebodevimage");
    assert!(st.links.is_empty());
    assert_eq!(
        st.dashboard_url.as_deref(),
        Some("https://clickstack.weebo.poc/search?service=weebodevimage")
    );
    assert_eq!(*s.operations_writes.lock().unwrap(), 1);
}

/// T3: 8 links at most, whatever the settings hold.
#[tokio::test]
async fn operations_status_is_bounded() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let many: Vec<(String, String)> = (0..12)
        .map(|i| {
            (
                format!("L{i}"),
                format!("https://g.weebo.poc/{i}/{{component}}"),
            )
        })
        .collect();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(OperationsSettings {
            links: many,
            ..ops()
        }));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let st = operations_of(&s, "team-weebo", "component.weebodevimage");
    assert_eq!(st.links.len(), catalog_domain::operations::MAX_LINKS);
    assert!(
        st.links
            .iter()
            .all(|l| l.url.len() <= 2048 && l.title.len() <= 40)
    );
}

/// RFC 0018 §4.2, §14: the contact is copied with the team, written on
/// change only, and removed when the annotation goes. An old CRD gets none.
#[tokio::test]
async fn the_contact_is_copied_on_change_and_leaves_with_its_annotation() {
    let f = forge();
    let mut s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let chat = "https://chat.weebo.poc/channel/weebo-astreinte";
    s.namespaces[0].contact = Some(chat.into());
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(
        status_of(&s, "weebodevimage").contact.as_deref(),
        Some(chat)
    );
    let writes = *s.writes.lock().unwrap();
    pass.run(at("2026-11-29T21:05:00Z")).await;
    assert_eq!(*s.writes.lock().unwrap(), writes, "same contact, no write");
    drop(pass);

    s.namespaces[0].contact = None;
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:10:00Z")).await;
    assert_eq!(status_of(&s, "weebodevimage").contact, None);
    drop(pass);

    s.namespaces[0].contact = Some(chat.into());
    let mut old =
        ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>).with_contact(false);
    old.run(at("2026-11-29T21:15:00Z")).await;
    assert_eq!(status_of(&s, "weebodevimage").contact, None);
}

/// A namespace without a team gives its projects no contact.
#[tokio::test]
async fn no_team_no_contact() {
    let f = forge();
    let mut s = store(vec![component("argocd", "x", &[IMAGE], &[])]);
    s.namespaces[2].contact = Some("#ops".into());
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(status_of(&s, "x").contact, None);
}

fn described(lifecycle: &str, links: &str) -> FileRead {
    FileRead::Found(
        format!(
            "kind: Component\nmetadata: {{name: x, links: [{links}]}}\nspec: {{owner: weebo, lifecycle: {lifecycle}}}\n"
        )
        .into_bytes(),
    )
}

fn runbook_of(s: &Store) -> Option<catalog_api::Check> {
    status_of(s, "weebodevimage")
        .checks
        .into_iter()
        .find(|c| c.name == "runbook")
}

/// RFC 0018 §4.2, §6.P.6: `runbook` on a production project with an Argo
/// CD facet only, `watch` without a runbook, `ok` with one; off by default;
/// never in the CatalogOperations (it is read where « à faire » reads).
#[tokio::test]
async fn the_runbook_check_follows_production_and_argocd() {
    let mut f = forge();
    f.files.insert(
        IMAGE.into(),
        described("production", "{url: 'https://d/x', title: Docs}"),
    );
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let apps = [app(
        "weebodevimage",
        "argocd",
        "team-weebo.weebodevimage",
        "Healthy",
    )];
    let mut off = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    off.run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(runbook_of(&s).is_none(), "off by default");
    drop(off);

    let mut on = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_plugins(super::runbook_plugin())
        .with_operations(Some(ops()));
    on.run_with(at("2026-11-29T21:05:00Z"), Some((&apps, &argo())))
        .await;
    let c = runbook_of(&s).unwrap();
    assert_eq!(
        (c.value, c.reason.as_str()),
        (catalog_api::CheckValue::Watch, "RunbookMissing")
    );
    assert!(
        s.operations.lock().unwrap().values().all(|o| o
            .status
            .links
            .iter()
            .all(|l| l.title != "runbook"))
    );
    // Without any Argo CD Application: no check at all.
    on.run_with(at("2026-11-29T21:10:00Z"), Some((&[], &argo())))
        .await;
    assert!(runbook_of(&s).is_none());
    drop(on);

    f.files.insert(
        IMAGE.into(),
        described(
            "production",
            "{url: 'https://wiki.weebo.poc/rb', title: ' RunBook '}",
        ),
    );
    let mut on = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_plugins(super::runbook_plugin());
    on.run_with(at("2026-11-29T22:00:00Z"), Some((&apps, &argo())))
        .await;
    let c = runbook_of(&s).unwrap();
    assert_eq!(c.value, catalog_api::CheckValue::Ok);
    drop(on);

    // A prototype: no check, and nothing said of a missing runbook.
    f.files.insert(IMAGE.into(), described("experimental", ""));
    let mut on = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_plugins(super::runbook_plugin());
    on.run_with(at("2026-11-29T23:00:00Z"), Some((&apps, &argo())))
        .await;
    assert!(runbook_of(&s).is_none());
}
