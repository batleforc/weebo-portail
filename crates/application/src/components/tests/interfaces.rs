//! RFC 0008 phases 4 and 5 in the pass: the `kind: API` of a project, its
//! definitions read by a relative path only (T4, §6.P.9, §6.P.10), nothing
//! of them kept (T5), the tied `IngressRoute`s (T12), `api-spec` and
//! `api-exposure`; then the `CatalogOperations` and its rights.

use catalog_api::{CheckValue, SpecState, TabSpec};
use catalog_domain::interfaces::{RouteView, route};

use super::*;

const OPENAPI: &str =
    "openapi: 3.1.0\ninfo:\n  title: secret-marker-title\n  version: '1'\npaths:\n  /x: {}\n";

/// A descriptor with four interfaces: one relative path, one URL towards
/// the metadata service (§6.P.9), one path out of the repository
/// (§6.P.10), one absolute path.
fn descriptor() -> FileRead {
    let api = |name: &str, text: &str| {
        format!(
            "---\nkind: API\nmetadata: {{name: {name}}}\nspec: {{type: openapi, lifecycle: production, owner: weebo, definition: {{$text: '{text}'}}}}\n"
        )
    };
    FileRead::Found(
        format!(
            "kind: Component\nmetadata: {{name: x}}\nspec: {{owner: weebo}}\n{}{}{}{}",
            api("app-api", "./docs/openapi.yaml"),
            api("imds", "https://169.254.169.254/latest/meta-data"),
            api("escape", "../../autre-depot/secret"),
            api("abs", "/etc/passwd"),
        )
        .into_bytes(),
    )
}

fn forge_with_apis() -> FakeForge {
    let mut f = forge();
    f.files.insert(IMAGE.to_owned(), descriptor());
    f.repo_files.lock().unwrap().insert(
        format!("{IMAGE} docs/openapi.yaml"),
        Ok(FileRead::Found(OPENAPI.as_bytes().to_vec())),
    );
    f
}

fn routes() -> Vec<RouteView> {
    let r = |ns: &str, host: &str| {
        route(&serde_json::json!({
            "metadata": { "name": "web", "namespace": ns,
                          "labels": { "catalog.weebo.io/component": "team-weebo.weebodevimage" } },
            "spec": { "routes": [ { "kind": "Rule", "match": format!("Host(`{host}`)") } ] }
        }))
        .unwrap()
    };
    vec![
        r("team-weebo", "image.weebo.poc"),
        r("argocd", "admin.image.weebo.poc"),
        // T12: another team's namespace, a workspace's: never tied.
        r("team-mobile", "spoof.weebo.poc"),
        r("dev-ws-max", "ws.weebo.poc"),
    ]
}

fn check<'a>(s: &'a ComponentStatus, name: &str) -> Option<&'a Check> {
    s.checks.iter().find(|c| c.name == name)
}

/// T4, §6.P.9, §6.P.10, T12: only the relative path inside the repository
/// is asked of the forge, at the head commit; the URL, the escaping and
/// the absolute paths are never asked, and their interface is « inconnu ».
#[tokio::test]
async fn only_a_path_inside_the_repository_is_ever_asked() {
    let f = forge_with_apis();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass =
        ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>).with_interfaces(true);
    let routes = routes();
    let r = pass
        .run_full(
            at("2026-11-29T21:00:00Z"),
            None,
            &ObjectsRead::new(),
            Some(&routes),
        )
        .await;
    assert!(r.errors.is_empty(), "{r:?}");
    let calls = f.calls.lock().unwrap().clone();
    let files: Vec<&String> = calls
        .iter()
        .filter(|c| c.starts_with("repo_file"))
        .collect();
    assert_eq!(
        files,
        [&format!("repo_file {IMAGE} docs/openapi.yaml @a1b2c3d")]
    );
    for word in ["169.254", "autre-depot", "etc/passwd", ".."] {
        assert!(!calls.iter().any(|c| c.contains(word)), "{word}: {calls:?}");
    }
    let st = status_of(&s, "weebodevimage");
    let specs: Vec<(&str, SpecState)> = st
        .interfaces
        .iter()
        .map(|i| (i.name.as_str(), i.spec))
        .collect();
    assert_eq!(
        specs,
        [
            ("app-api", SpecState::Readable),
            ("imds", SpecState::Unknown),
            ("escape", SpecState::Unknown),
            ("abs", SpecState::Unknown),
        ]
    );
    assert_eq!(
        st.interfaces[1].link.as_deref(),
        Some("https://169.254.169.254/latest/meta-data")
    );
    let spec = check(&st, "api-spec").unwrap();
    assert_eq!(
        (spec.value, spec.reason.as_str()),
        (CheckValue::Unknown, "SpecNotRead")
    );
    assert_eq!(
        st.exposed_hosts,
        ["admin.image.weebo.poc", "image.weebo.poc"]
    );
    assert_eq!(check(&st, "api-exposure").unwrap().value, CheckValue::Ok);

    // T5: not a byte of the definition in the status.
    let text = serde_json::to_string(&st).unwrap();
    assert!(!text.contains("secret-marker"), "{text}");

    // A commit never changes: the definition is not read again.
    pass.run_full(
        at("2026-11-29T21:20:00Z"),
        None,
        &ObjectsRead::new(),
        Some(&routes),
    )
    .await;
    let again = f
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.starts_with("repo_file"))
        .count();
    assert_eq!(again, 1);
}

/// RFC 0008 §4.2: a missing definition is « à faire »; a forge that does
/// not answer keeps the last state; the routes not listed keep the hosts.
#[tokio::test]
async fn a_missing_definition_is_to_do_and_silence_keeps_the_last_state() {
    let mut f = forge();
    f.files.insert(
        IMAGE.to_owned(),
        FileRead::Found(
            b"kind: Component\nmetadata: {name: x}\nspec: {owner: weebo}\n---\nkind: API\nmetadata: {name: a}\nspec: {type: openapi, lifecycle: p, owner: weebo, definition: {$text: docs/none.json}}\n---\nkind: API\nmetadata: {name: b}\nspec: {type: openapi}\n".to_vec(),
        ),
    );
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass =
        ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>).with_interfaces(true);
    let routes = routes();
    pass.run_full(
        at("2026-11-29T21:00:00Z"),
        None,
        &ObjectsRead::new(),
        Some(&routes),
    )
    .await;
    let st = status_of(&s, "weebodevimage");
    let spec = check(&st, "api-spec").unwrap();
    assert_eq!(
        (spec.value, spec.reason.as_str()),
        (CheckValue::Todo, "SpecUnreadable")
    );
    let warning = st
        .conditions
        .iter()
        .find(|c| c.type_ == reason::INTERFACE_INVALID)
        .unwrap();
    assert!(warning.message.contains("spec.lifecycle"), "{warning:?}");

    // The forge falls silent, the routes are not listed: all is kept.
    f.repo.lock().unwrap().insert(
        IMAGE.into(),
        Err(ForgeFailure::Unreachable("HTTP 502".into())),
    );
    pass.run_full(at("2026-11-29T21:20:00Z"), None, &ObjectsRead::new(), None)
        .await;
    let kept = status_of(&s, "weebodevimage");
    assert_eq!(kept.interfaces, st.interfaces);
    assert_eq!(kept.exposed_hosts, st.exposed_hosts);
    assert_eq!(check(&kept, "api-spec"), check(&st, "api-spec"));
    assert!(
        kept.conditions
            .iter()
            .any(|c| c.type_ == reason::INTERFACE_INVALID)
    );
}

/// The feature off: nothing read, nothing left in the status.
#[tokio::test]
async fn the_feature_off_reads_and_leaves_nothing() {
    let f = forge_with_apis();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut on =
        ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>).with_interfaces(true);
    on.run_full(at("2026-11-29T21:00:00Z"), None, &ObjectsRead::new(), None)
        .await;
    assert!(!status_of(&s, "weebodevimage").interfaces.is_empty());
    let g = forge_with_apis();
    let mut off = ComponentPass::new(&s, vec![entry(&g)], None::<Mirrors<NoMirrors>>);
    let routes = routes();
    off.run_full(
        at("2026-11-29T21:30:00Z"),
        None,
        &ObjectsRead::new(),
        Some(&routes),
    )
    .await;
    let st = status_of(&s, "weebodevimage");
    assert!(st.interfaces.is_empty() && st.exposed_hosts.is_empty());
    assert!(check(&st, "api-spec").is_none() && check(&st, "api-exposure").is_none());
    assert!(
        !g.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("repo_file"))
    );
}

pub(super) fn ops() -> OperationsSettings {
    OperationsSettings {
        links: vec![(
            "Supervision".into(),
            "https://clickstack.weebo.poc/search?service={component}".into(),
        )],
        public_namespace: "catalog-public".into(),
        crd_links: true,
        changelog: true,
    }
}

pub(super) fn with_operations(
    mut c: ComponentView,
    visibility: Option<Visibility>,
    with: &[&str],
) -> ComponentView {
    c.spec.tabs = [(
        "operations".to_owned(),
        TabSpec {
            visibility,
            shared_with: with.iter().map(|s| (*s).to_owned()).collect(),
        },
    )]
    .into();
    c
}

/// Phase 5, T2: the link lands in `component.<name>`; `tabs.operations`
/// gives a read by name to a team that reads the project, nothing (and
/// `TabWiderThanProject`) to one that does not; a public tab of a public
/// project has its copy; the feature off sweeps the objects and rights.
#[tokio::test]
async fn the_operations_tab_follows_its_tab_never_wider() {
    let f = forge();
    let mut public = with_operations(
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        Some(Visibility::Public),
        &["mobile", "ghost"],
    );
    public.spec.visibility = Visibility::Public;
    let s = store(vec![public]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()));
    // Twice: the finalizer first, then the public copies.
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert!(r.errors.is_empty(), "{r:?}");
    let all = s.operations.lock().unwrap().clone();
    let own = &all[&(
        "team-weebo".to_owned(),
        "component.weebodevimage".to_owned(),
    )];
    assert_eq!(
        own.status.dashboard_url.as_deref(),
        Some("https://clickstack.weebo.poc/search?service=weebodevimage")
    );
    assert_eq!(own.owner.as_ref().unwrap().0, "weebodevimage");
    assert!(all.contains_key(&(
        "catalog-public".to_owned(),
        "component.team-weebo.weebodevimage".to_owned()
    )));
    let g = s.grants.lock().unwrap()["team-weebo"].clone();
    assert_eq!(g.operations_readers, ["labsso:max@weebo.internal"]);
    assert_eq!(g.operations_shares.len(), 1);
    assert_eq!(g.operations_shares[0].subjects, ["labsso:m@weebo.internal"]);
    // No Build right: that feature is off.
    assert!(g.build_readers.is_empty() && g.build_shares.is_empty());
    let st = status_of(&s, "weebodevimage");
    let wider = st
        .conditions
        .iter()
        .find(|c| c.type_ == reason::TAB_WIDER_THAN_PROJECT)
        .unwrap();
    assert!(wider.message.contains("tabs.operations") && wider.message.contains("ghost"));
    // No check of this tab in the Component (it has none at all).
    assert!(st.checks.iter().all(|c| !c.name.contains("operation")));

    let mut off = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    off.run(at("2026-11-29T22:00:00Z")).await;
    assert!(s.operations.lock().unwrap().is_empty());
    let g = s.grants.lock().unwrap()["team-weebo"].clone();
    assert!(g.operations_readers.is_empty() && g.operations_shares.is_empty());
}

/// T3 (RFC 0008): an unconfirmed project has no Exploitation either.
#[tokio::test]
async fn an_unconfirmed_project_has_no_operations() {
    let f = forge();
    let s = store(vec![component(
        "team-mobile",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_operations(Some(ops()));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    assert!(s.operations.lock().unwrap().is_empty());
}

/// A type without a rule is « inconnu » and its definition never fetched.
#[tokio::test]
async fn a_type_without_a_rule_is_not_fetched() {
    let mut f = forge();
    f.files.insert(
        IMAGE.to_owned(),
        FileRead::Found(
            b"kind: Component\nmetadata: {name: x}\nspec: {owner: weebo}\n---\nkind: API\nmetadata: {name: a}\nspec: {type: soap, lifecycle: p, owner: weebo, definition: {$text: docs/a.wsdl}}\n".to_vec(),
        ),
    );
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass =
        ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>).with_interfaces(true);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(
        status_of(&s, "weebodevimage").interfaces[0].spec,
        SpecState::Unknown
    );
    assert!(
        !f.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("repo_file"))
    );
}
