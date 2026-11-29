use std::sync::Mutex;

use catalog_api::{LABEL_TEAM_NAMESPACE, LABEL_WORKSPACE_NAMESPACE, Visibility, reason};

use super::*;

struct Store {
    namespaces: Vec<NamespaceView>,
    components: Mutex<Vec<ComponentView>>,
    users: Mutex<Result<Vec<UserView>, String>>,
    grants: Mutex<BTreeMap<String, NamespaceGrants>>,
    writes: Mutex<usize>,
    unclaimed: Mutex<BTreeSet<String>>,
}

impl ComponentStore for &Store {
    async fn namespaces(&self) -> Result<Vec<NamespaceView>, PortError> {
        Ok(self.namespaces.clone())
    }
    async fn components(&self) -> Result<Vec<ComponentView>, PortError> {
        Ok(self.components.lock().unwrap().clone())
    }
    async fn write_status(
        &self,
        c: &ComponentView,
        status: &ComponentStatus,
    ) -> Result<(), PortError> {
        let mut w = self.writes.lock().unwrap();
        *w = w.saturating_add(1);
        drop(w);
        for o in self.components.lock().unwrap().iter_mut() {
            if o.namespace == c.namespace && o.name == c.name {
                o.status = Some(status.clone());
            }
        }
        Ok(())
    }
    async fn users(&self) -> Result<Vec<UserView>, PortError> {
        self.users.lock().unwrap().clone().map_err(PortError)
    }
    async fn teams(&self) -> Result<BTreeSet<String>, PortError> {
        Ok(["weebo".to_owned(), "mobile".to_owned()].into())
    }
    async fn apply_grants(
        &self,
        namespace: &str,
        grants: &NamespaceGrants,
        _: &BTreeMap<String, String>,
    ) -> Result<(), PortError> {
        self.grants
            .lock()
            .unwrap()
            .insert(namespace.into(), grants.clone());
        Ok(())
    }
    async fn discovered(&self) -> Result<Vec<String>, PortError> {
        Ok(self.unclaimed.lock().unwrap().iter().cloned().collect())
    }
    async fn apply_discovered(&self, name: &str, _: &ComponentSpec) -> Result<(), PortError> {
        self.unclaimed.lock().unwrap().insert(name.into());
        Ok(())
    }
    async fn delete_discovered(&self, name: &str) -> Result<(), PortError> {
        self.unclaimed.lock().unwrap().remove(name);
        Ok(())
    }
}

/// Recorded answers per repository, and every call made.
#[derive(Default)]
struct FakeForge {
    repo: Mutex<BTreeMap<String, Result<RepoMeta, ForgeFailure>>>,
    files: BTreeMap<String, FileRead>,
    calls: Mutex<Vec<String>>,
}

impl Forge for &FakeForge {
    async fn repo(&self, slug: &Slug) -> Result<RepoMeta, ForgeFailure> {
        self.calls.lock().unwrap().push(format!("repo {slug}"));
        self.repo
            .lock()
            .unwrap()
            .get(&slug.to_string())
            .cloned()
            .unwrap_or(Err(ForgeFailure::Unreachable("HTTP 404".into())))
    }
    async fn descriptor(&self, slug: &Slug, _: &str) -> Result<FileRead, ForgeFailure> {
        self.calls.lock().unwrap().push(format!("file {slug}"));
        Ok(self
            .files
            .get(&slug.to_string())
            .cloned()
            .unwrap_or(FileRead::Absent))
    }
    async fn head(&self, slug: &Slug, _: &str) -> Result<String, ForgeFailure> {
        self.calls.lock().unwrap().push(format!("head {slug}"));
        Ok("a1b2c3d".into())
    }
}

struct NoMirrors;

impl MirrorSource for NoMirrors {
    async fn list(&self) -> Result<Vec<MirrorView>, PortError> {
        Ok(vec![MirrorView {
            owner: "batleforc-org".into(),
            name: "weebo-si".into(),
        }])
    }
}

const IMAGE: &str = "batleforc-org/WeeboDevImage";
const FORGEJO_OP: &str = "weebo-si-operator/weebo-forgejo";

fn meta() -> RepoMeta {
    RepoMeta {
        private: false,
        default_branch: "main".into(),
        archived: false,
        url: None,
    }
}

fn owner(team: &str) -> FileRead {
    FileRead::Found(
        format!("kind: Component\nmetadata: {{name: x}}\nspec: {{owner: {team}}}\n").into_bytes(),
    )
}

fn forge() -> FakeForge {
    FakeForge {
        repo: Mutex::new(
            [
                (IMAGE.to_owned(), Ok(meta())),
                (FORGEJO_OP.to_owned(), Ok(meta())),
            ]
            .into(),
        ),
        files: [
            (IMAGE.to_owned(), owner("weebo")),
            (FORGEJO_OP.to_owned(), owner("mobile")),
        ]
        .into(),
        calls: Mutex::default(),
    }
}

fn ns(name: &str, labels: &[(&str, &str)]) -> NamespaceView {
    NamespaceView {
        name: name.into(),
        labels: labels
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
    }
}

fn component(namespace: &str, name: &str, slugs: &[&str], shared: &[&str]) -> ComponentView {
    ComponentView {
        namespace: namespace.into(),
        name: name.into(),
        uid: format!("uid-{name}"),
        labels: BTreeMap::new(),
        spec: ComponentSpec {
            locations: slugs
                .iter()
                .map(|s| LocationRef {
                    forge: "forgejo".into(),
                    slug: (*s).into(),
                })
                .collect(),
            visibility: Visibility::Team,
            shared_with: shared.iter().map(|s| (*s).into()).collect(),
        },
        status: None,
    }
}

fn store(components: Vec<ComponentView>) -> Store {
    Store {
        namespaces: vec![
            ns("team-weebo", &[(LABEL_TEAM_NAMESPACE, "weebo")]),
            ns("team-mobile", &[(LABEL_TEAM_NAMESPACE, "mobile")]),
            ns("argocd", &[]),
            ns(
                "dev-ws-max",
                &[
                    (LABEL_TEAM_NAMESPACE, "weebo"),
                    (LABEL_WORKSPACE_NAMESPACE, "true"),
                ],
            ),
        ],
        components: Mutex::new(components),
        users: Mutex::new(Ok(vec![
            UserView {
                email: Some("max@weebo.internal".into()),
                team: Some("weebo".into()),
                active: true,
            },
            UserView {
                email: Some("m@weebo.internal".into()),
                team: Some("mobile".into()),
                active: true,
            },
        ])),
        grants: Mutex::default(),
        writes: Mutex::default(),
        unclaimed: Mutex::default(),
    }
}

fn entry(f: &FakeForge) -> ForgeEntry<&FakeForge> {
    ForgeEntry::new(
        ForgeView {
            id: "forgejo".into(),
            allowed_owners: vec!["batleforc-org".into(), "weebo-si-operator".into()],
        },
        f,
        SignedDuration::from_mins(15),
    )
}

fn at(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn reason_of(store: &Store, name: &str) -> String {
    let c = store.components.lock().unwrap();
    let c = c.iter().find(|c| c.name == name).unwrap();
    c.status.as_ref().unwrap().ready().unwrap().reason.clone()
}

/// T14 (cadence) / §6.P.2: a forge is read at its poll, never more, and an
/// unchanged status is not written again.
#[tokio::test]
async fn forges_are_read_at_their_cadence_and_unchanged_status_is_not_rewritten() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 3, "{:?}", f.calls.lock().unwrap());
    assert_eq!(r.beats, vec!["forgejo".to_owned()]);
    assert_eq!(reason_of(&s, "weebodevimage"), reason::READY);
    assert_eq!(*s.writes.lock().unwrap(), 1);

    let r = pass.run(at("2026-11-29T21:10:00Z")).await;
    assert_eq!(r.forge_calls, 0);
    assert_eq!(*s.writes.lock().unwrap(), 1, "same status, no write");
    assert_eq!(r.beats, vec!["forgejo".to_owned()]);

    let r = pass.run(at("2026-11-29T21:15:00Z")).await;
    assert_eq!(r.forge_calls, 3);
}

/// §6.P.5: the second location of another team is read for its
/// descriptor only: no head commit is ever asked of it.
#[tokio::test]
async fn an_unconfirmed_location_gets_no_status_call() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE, FORGEJO_OP],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let calls = f.calls.lock().unwrap().clone();
    assert!(calls.contains(&format!("head {IMAGE}")));
    assert!(!calls.contains(&format!("head {FORGEJO_OP}")), "{calls:?}");
    let c = s.components.lock().unwrap();
    let st = c[0].status.as_ref().unwrap();
    assert!(!st.locations[1].confirmed && st.locations[1].head.is_none());
}

/// T13, §6.P.6: no forge call for a workspace namespace or a forbidden
/// location.
#[tokio::test]
async fn refused_declarations_cost_no_forge_call() {
    let f = forge();
    let s = store(vec![
        component("dev-ws-max", "sneaky", &[IMAGE], &[]),
        component("team-mobile", "linux", &["torvalds/linux"], &[]),
    ]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 0);
    assert_eq!(reason_of(&s, "sneaky"), reason::NOT_A_TEAM_NAMESPACE);
    assert_eq!(reason_of(&s, "linux"), reason::LOCATION_NOT_ALLOWED);
}

/// Table of answers: a quota stops the calls until it lifts, keeps the
/// state, and stops the forge's beat.
#[tokio::test]
async fn a_quota_waits_and_keeps_the_last_state() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    f.repo.lock().unwrap().insert(
        IMAGE.into(),
        Err(ForgeFailure::Quota {
            retry_after_secs: Some(3600),
        }),
    );
    let r = pass.run(at("2026-11-29T21:15:00Z")).await;
    assert_eq!(r.forge_calls, 1);
    assert!(r.beats.is_empty());
    assert_eq!(reason_of(&s, "weebodevimage"), reason::FORGE_UNREACHABLE);
    let kept = s.components.lock().unwrap()[0].status.clone().unwrap();
    assert_eq!(kept.locations[0].head.as_deref(), Some("a1b2c3d"));
    let r = pass.run(at("2026-11-29T21:30:00Z")).await;
    assert_eq!(r.forge_calls, 0, "blocked until the quota lifts");
}

/// §6.P.8 / T6: a share follows `sharedWith`, and a failed users listing
/// leaves the rights as they are.
#[tokio::test]
async fn shares_follow_the_declaration_and_survive_a_failed_listing() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &["mobile"],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let g = s.grants.lock().unwrap()["team-weebo"].clone();
    assert_eq!(g.team_readers, vec!["labsso:max@weebo.internal".to_owned()]);
    assert_eq!(
        g.shares[0].subjects,
        vec!["labsso:m@weebo.internal".to_owned()]
    );
    assert!(s.grants.lock().unwrap()["team-mobile"].shares.is_empty());

    s.components.lock().unwrap()[0].spec.shared_with.clear();
    pass.run(at("2026-11-29T21:10:00Z")).await;
    assert!(s.grants.lock().unwrap()["team-weebo"].shares.is_empty());

    s.grants.lock().unwrap().clear();
    *s.users.lock().unwrap() = Err("apiserver down".into());
    let r = pass.run(at("2026-11-29T21:20:00Z")).await;
    assert!(s.grants.lock().unwrap().is_empty(), "nothing applied");
    assert!(r.errors.iter().any(|e| e.contains("rights left unchanged")));
}

/// A declaration refused later (owner changed) loses its share.
#[tokio::test]
async fn a_refused_declaration_loses_its_share() {
    let mut f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &["mobile"],
    )]);
    {
        let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
        pass.run(at("2026-11-29T21:00:00Z")).await;
    }
    assert_eq!(s.grants.lock().unwrap()["team-weebo"].shares.len(), 1);
    f.files.insert(IMAGE.into(), owner("mobile"));
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:30:00Z")).await;
    assert_eq!(reason_of(&s, "weebodevimage"), reason::OWNER_NOT_CONFIRMED);
    assert!(s.grants.lock().unwrap()["team-weebo"].shares.is_empty());
    let st = s.components.lock().unwrap()[0].status.clone().unwrap();
    assert!(st.descriptor.is_none() && st.locations.is_empty());
}

#[tokio::test]
async fn undeclared_mirrors_are_written_unclaimed_and_beat() {
    let f = forge();
    let s = store(vec![]);
    s.unclaimed
        .lock()
        .unwrap()
        .insert("forgejo.gone.repo".into());
    let mirrors = Mirrors {
        source: NoMirrors,
        forge: "forgejo".into(),
    };
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], Some(mirrors));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert!(r.beats.contains(&SOURCE_FORGEJO_CR.to_owned()));
    let names: Vec<String> = s.unclaimed.lock().unwrap().iter().cloned().collect();
    assert_eq!(names, vec!["forgejo.batleforc-org.weebo-si".to_owned()]);
}

fn argo() -> ArgocdSettings {
    ArgocdSettings {
        namespace: "argocd".into(),
        url: "https://argo.weebo.poc".into(),
    }
}

/// An Application labelled for `target` in `namespace`.
fn app(name: &str, namespace: &str, target: &str, health: &str) -> ApplicationView {
    ApplicationView {
        name: name.into(),
        namespace: namespace.into(),
        repo_urls: Vec::new(),
        labels: [(catalog_api::LABEL_COMPONENT.to_owned(), target.to_owned())].into(),
        sync: Some("OutOfSync".into()),
        health: Some(health.into()),
    }
}

fn status_of(store: &Store, name: &str) -> ComponentStatus {
    let c = store.components.lock().unwrap();
    c.iter()
        .find(|c| c.name == name)
        .unwrap()
        .status
        .clone()
        .unwrap()
}

/// RFC 0008 phase 1: a confirmed project gets its Applications and the
/// `argocd` check; a refused one gets none; a workspace namespace cannot
/// tie an Application; a failed listing keeps the last checks.
#[tokio::test]
async fn the_argocd_check_follows_the_applications_of_confirmed_projects() {
    let f = forge();
    let s = store(vec![
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        component("team-mobile", "stolen", &[IMAGE], &[]),
    ]);
    let apps = [
        app(
            "che-user-batleforc-test",
            "argocd",
            "team-weebo.weebodevimage",
            "Degraded",
        ),
        app(
            "from-a-workspace",
            "dev-ws-max",
            "team-weebo.weebodevimage",
            "Healthy",
        ),
        app("for-stolen", "argocd", "team-mobile.stolen", "Degraded"),
    ];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    let names: Vec<&str> = st.facets.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["che-user-batleforc-test"]);
    assert_eq!(st.checks.len(), 1);
    assert_eq!(st.checks[0].value, catalog_api::CheckValue::Todo);
    assert_eq!(st.checks[0].reason, "Degraded");
    assert_eq!(st.summary.map(|s| s.todo), Some(1));
    let refused = status_of(&s, "stolen");
    assert!(refused.facets.is_empty() && refused.checks.is_empty() && refused.summary.is_none());

    // The argocd source fails: the last facets and checks stay.
    pass.run_with(at("2026-11-29T21:10:00Z"), None).await;
    assert_eq!(status_of(&s, "weebodevimage").checks, st.checks);
}

/// Threat T13 (RFC 0008): the status stays bounded (32 facets, one check),
/// and two identical passes write it once.
#[tokio::test]
async fn a_status_is_bounded_and_written_once_for_two_identical_passes() {
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let apps: Vec<ApplicationView> = (0..65)
        .map(|i| {
            app(
                &format!("app-{i:02}"),
                "argocd",
                "team-weebo.weebodevimage",
                "Healthy",
            )
        })
        .collect();
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    assert_eq!(st.facets.len(), catalog_api::MAX_FACETS);
    assert!(st.checks.len() <= catalog_api::MAX_CHECKS);
    assert_eq!(*s.writes.lock().unwrap(), 1);
    pass.run_with(at("2026-11-29T21:05:00Z"), Some((&apps, &settings)))
        .await;
    assert_eq!(*s.writes.lock().unwrap(), 1, "same picture, no write");
}
