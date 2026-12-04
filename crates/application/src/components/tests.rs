use std::sync::Mutex;

use catalog_api::{LABEL_TEAM_NAMESPACE, LABEL_WORKSPACE_NAMESPACE, Visibility, reason};

use super::*;

struct Store {
    namespaces: Vec<NamespaceView>,
    components: Mutex<Vec<ComponentView>>,
    users: Mutex<Result<Vec<UserView>, String>>,
    grants: Mutex<BTreeMap<String, NamespaceGrants>>,
    writes: Mutex<usize>,
    unclaimed: Mutex<BTreeMap<String, ComponentSpec>>,
    unclaimed_writes: Mutex<usize>,
    /// The copies of `catalog-public`, and how often one was written.
    copies: Mutex<BTreeMap<String, ComponentView>>,
    copy_writes: Mutex<usize>,
    /// RFC 0008 phase 3: the CatalogBuilds by `(namespace, name)`, their
    /// writes, and the bricks' statuses.
    builds: Mutex<BTreeMap<(String, String), BuildWant>>,
    build_writes: Mutex<usize>,
    resources: Mutex<BTreeMap<String, ResourceStatus>>,
    /// RFC 0008 phase 5: the CatalogOperations by `(namespace, name)`.
    operations: Mutex<BTreeMap<(String, String), OperationsWant>>,
    operations_writes: Mutex<usize>,
    /// RFC 0019: the listing of the CatalogOperations fails.
    operations_fail: Mutex<bool>,
    /// RFC 0020: the CatalogPanels by `(namespace, name)`, and their writes.
    panels: Mutex<BTreeMap<(String, String), PanelWant>>,
    panel_writes: Mutex<usize>,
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
    async fn discovered(&self) -> Result<Vec<(String, ComponentSpec)>, PortError> {
        let all = self.unclaimed.lock().unwrap();
        Ok(all.iter().map(|(n, s)| (n.clone(), s.clone())).collect())
    }
    async fn apply_discovered(&self, name: &str, spec: &ComponentSpec) -> Result<(), PortError> {
        let mut w = self.unclaimed_writes.lock().unwrap();
        *w = w.saturating_add(1);
        drop(w);
        self.unclaimed
            .lock()
            .unwrap()
            .insert(name.into(), spec.clone());
        Ok(())
    }
    async fn delete_discovered(&self, name: &str) -> Result<(), PortError> {
        self.unclaimed.lock().unwrap().remove(name);
        Ok(())
    }
    async fn published(&self) -> Result<Vec<ComponentView>, PortError> {
        Ok(self.copies.lock().unwrap().values().cloned().collect())
    }
    async fn apply_published(
        &self,
        name: &str,
        source: &str,
        spec: &ComponentSpec,
        status: &ComponentStatus,
    ) -> Result<(), PortError> {
        let mut w = self.copy_writes.lock().unwrap();
        *w = w.saturating_add(1);
        drop(w);
        let mut copy = component("catalog-public", name, &[], &[]);
        copy.labels = [
            (LABEL_ORIGIN.to_owned(), "published".to_owned()),
            ("catalog.weebo.io/source".to_owned(), source.to_owned()),
        ]
        .into();
        copy.spec = spec.clone();
        copy.status = Some(status.clone());
        self.copies.lock().unwrap().insert(name.into(), copy);
        Ok(())
    }
    async fn delete_published(&self, name: &str) -> Result<(), PortError> {
        self.copies.lock().unwrap().remove(name);
        Ok(())
    }
    async fn set_finalizer(&self, c: &ComponentView, on: bool) -> Result<(), PortError> {
        let mut all = self.components.lock().unwrap();
        // The apiserver lets a deleting object go once its finalizer is off.
        all.retain(|o| !(o.namespace == c.namespace && o.name == c.name && o.deleting && !on));
        for o in all.iter_mut() {
            if o.namespace == c.namespace && o.name == c.name {
                o.finalized = on;
            }
        }
        Ok(())
    }
    async fn builds(&self) -> Result<Vec<BuildView>, PortError> {
        Ok(self
            .builds
            .lock()
            .unwrap()
            .values()
            .map(|b| BuildView {
                namespace: b.namespace.clone(),
                name: b.name.clone(),
                status: Some(b.status.clone()),
            })
            .collect())
    }
    async fn apply_build(&self, b: &BuildWant) -> Result<(), PortError> {
        let mut w = self.build_writes.lock().unwrap();
        *w = w.saturating_add(1);
        drop(w);
        self.builds
            .lock()
            .unwrap()
            .insert((b.namespace.clone(), b.name.clone()), b.clone());
        Ok(())
    }
    async fn delete_build(&self, namespace: &str, name: &str) -> Result<(), PortError> {
        self.builds
            .lock()
            .unwrap()
            .remove(&(namespace.to_owned(), name.to_owned()));
        Ok(())
    }
    async fn resources(&self) -> Result<Vec<BuildView<ResourceStatus>>, PortError> {
        Ok(self
            .resources
            .lock()
            .unwrap()
            .iter()
            .map(|(name, st)| BuildView {
                namespace: "catalog-unclaimed".into(),
                name: name.clone(),
                status: Some(st.clone()),
            })
            .collect())
    }
    async fn write_resource_status(
        &self,
        _: &str,
        name: &str,
        status: &ResourceStatus,
    ) -> Result<(), PortError> {
        self.resources
            .lock()
            .unwrap()
            .insert(name.to_owned(), status.clone());
        Ok(())
    }
    async fn operations(&self) -> Result<Vec<BuildView<CatalogOperationsStatus>>, PortError> {
        if *self.operations_fail.lock().unwrap() {
            return Err(PortError("listing refused".into()));
        }
        Ok(self
            .operations
            .lock()
            .unwrap()
            .values()
            .map(|o| BuildView {
                namespace: o.namespace.clone(),
                name: o.name.clone(),
                status: Some(o.status.clone()),
            })
            .collect())
    }
    async fn panels(&self) -> Result<Vec<BuildView<CatalogPanelStatus>>, PortError> {
        Ok(self
            .panels
            .lock()
            .unwrap()
            .values()
            .map(|p| BuildView {
                namespace: p.namespace.clone(),
                name: p.name.clone(),
                status: Some(p.status.clone()),
            })
            .collect())
    }
    async fn apply_panel(&self, p: &PanelWant) -> Result<(), PortError> {
        let mut w = self.panel_writes.lock().unwrap();
        *w = w.saturating_add(1);
        drop(w);
        self.panels
            .lock()
            .unwrap()
            .insert((p.namespace.clone(), p.name.clone()), p.clone());
        Ok(())
    }
    async fn delete_panel(&self, namespace: &str, name: &str) -> Result<(), PortError> {
        self.panels
            .lock()
            .unwrap()
            .remove(&(namespace.to_owned(), name.to_owned()));
        Ok(())
    }
    async fn apply_operations(&self, o: &OperationsWant) -> Result<(), PortError> {
        let mut w = self.operations_writes.lock().unwrap();
        *w = w.saturating_add(1);
        drop(w);
        self.operations
            .lock()
            .unwrap()
            .insert((o.namespace.clone(), o.name.clone()), o.clone());
        Ok(())
    }
    async fn delete_operations(&self, namespace: &str, name: &str) -> Result<(), PortError> {
        self.operations
            .lock()
            .unwrap()
            .remove(&(namespace.to_owned(), name.to_owned()));
        Ok(())
    }
}

/// Recorded answers per repository, and every call made.
#[derive(Default)]
struct FakeForge {
    repo: Mutex<BTreeMap<String, Result<RepoMeta, ForgeFailure>>>,
    files: BTreeMap<String, FileRead>,
    calls: Mutex<Vec<String>>,
    /// Head commit per repository (default `a1b2c3d`).
    heads: Mutex<BTreeMap<String, String>>,
    /// Technology files (RFC 0008 phase 2, RFC 0014 phase 3) by
    /// `slug path`; absent by default. The tree lists them, unless `trees`
    /// says otherwise.
    root: Mutex<BTreeMap<String, Result<FileRead, ForgeFailure>>>,
    /// A tree answer by slug, in place of the one drawn from `root`.
    trees: Mutex<BTreeMap<String, Result<TreeAnswer, ForgeFailure>>>,
    /// Commit statuses (phase 3) by slug; none by default.
    statuses: Mutex<BTreeMap<String, Result<Vec<catalog_api::CommitStatus>, ForgeFailure>>>,
    /// Repository files (phase 4) by `slug path`; absent by default.
    repo_files: Mutex<BTreeMap<String, Result<FileRead, ForgeFailure>>>,
    /// RFC 0010: the `protected` of every branch (none by default).
    protected: Mutex<Option<bool>>,
    /// RFC 0017: the head of `slug branch` for a branch other than `main`.
    branches: Mutex<BTreeMap<String, Result<String, ForgeFailure>>>,
    /// RFC 0017 phase 2: the first page of tags by slug (empty by default).
    tags: Mutex<BTreeMap<String, Result<TagPage, ForgeFailure>>>,
    /// RFC 0017 phase 3: the release body by `slug tag` (none by default).
    releases: Mutex<BTreeMap<String, Result<Option<String>, ForgeFailure>>>,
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
    async fn head(&self, slug: &Slug, branch: &str) -> Result<BranchHead, ForgeFailure> {
        // RFC 0017: a branch other than `main` answers from `branches`,
        // `404` (a tag) when it is not there.
        if branch != "main" {
            self.calls
                .lock()
                .unwrap()
                .push(format!("head {slug} {branch}"));
            return self
                .branches
                .lock()
                .unwrap()
                .get(&format!("{slug} {branch}"))
                .cloned()
                .unwrap_or(Err(ForgeFailure::Unreachable("HTTP 404".into())))
                .map(|commit| BranchHead {
                    commit,
                    protected: None,
                });
        }
        self.calls.lock().unwrap().push(format!("head {slug}"));
        Ok(self
            .heads
            .lock()
            .unwrap()
            .get(&slug.to_string())
            .cloned()
            .map_or_else(
                || BranchHead {
                    commit: "a1b2c3d".into(),
                    protected: *self.protected.lock().unwrap(),
                },
                |commit| BranchHead {
                    commit,
                    protected: *self.protected.lock().unwrap(),
                },
            ))
    }
    async fn tech_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &catalog_domain::interfaces::RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("root {slug} {} @{rev}", path.as_str()));
        self.root
            .lock()
            .unwrap()
            .get(&format!("{slug} {}", path.as_str()))
            .cloned()
            .unwrap_or(Ok(FileRead::Absent))
    }
    async fn tree(&self, slug: &Slug, rev: &str) -> Result<TreeAnswer, ForgeFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("tree {slug} @{rev}"));
        if let Some(a) = self.trees.lock().unwrap().get(&slug.to_string()) {
            return a.clone();
        }
        let prefix = format!("{slug} ");
        let entries = self
            .root
            .lock()
            .unwrap()
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .map(|path| catalog_domain::technologies::tree::TreeEntry {
                path: path.to_owned(),
                kind: "blob".into(),
                mode: "100644".into(),
            })
            .collect();
        Ok(TreeAnswer {
            read: TreeRead::Listed(entries),
            pages: 1,
        })
    }
    /// The recorded statuses, as Forgejo's combined status says them.
    async fn commit_statuses(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> Result<Vec<StatusBody>, ForgeFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("statuses {slug} @{rev}"));
        let all = self
            .statuses
            .lock()
            .unwrap()
            .get(&slug.to_string())
            .cloned()
            .unwrap_or(Ok(Vec::new()))?;
        let items: Vec<String> = all
            .iter()
            .map(|s| {
                let state = match s.state {
                    catalog_api::StatusState::Success => "success",
                    catalog_api::StatusState::Failure => "failure",
                    catalog_api::StatusState::Pending => "pending",
                    catalog_api::StatusState::Other => "warning",
                };
                format!(
                    r#"{{"context":"{}","state":"{state}","target_url":"{}"}}"#,
                    s.name,
                    s.link.clone().unwrap_or_default()
                )
            })
            .collect();
        Ok(vec![StatusBody::Combined(
            format!(r#"{{"statuses":[{}]}}"#, items.join(",")).into_bytes(),
        )])
    }
    async fn repo_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &catalog_domain::interfaces::RepoPath,
    ) -> Result<FileRead, ForgeFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("repo_file {slug} {} @{rev}", path.as_str()));
        // RFC 0017 phase 3: a file at one commit (`slug path @rev`) first.
        let files = self.repo_files.lock().unwrap();
        files
            .get(&format!("{slug} {} @{rev}", path.as_str()))
            .or_else(|| files.get(&format!("{slug} {}", path.as_str())))
            .cloned()
            .unwrap_or(Ok(FileRead::Absent))
    }
    async fn tags(&self, slug: &Slug) -> Result<TagPage, ForgeFailure> {
        self.calls.lock().unwrap().push(format!("tags {slug}"));
        self.tags
            .lock()
            .unwrap()
            .get(&slug.to_string())
            .cloned()
            .unwrap_or(Ok(TagPage::default()))
    }
    async fn release(&self, slug: &Slug, tag: &str) -> Result<Option<String>, ForgeFailure> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("release {slug} {tag}"));
        self.releases
            .lock()
            .unwrap()
            .get(&format!("{slug} {tag}"))
            .cloned()
            .unwrap_or(Ok(None))
    }
}

struct NoMirrors;

impl MirrorSource for NoMirrors {
    async fn list(&self) -> Result<Vec<MirrorView>, PortError> {
        Ok(vec![MirrorView {
            owner: "batleforc-org".into(),
            name: "weebo-si".into(),
            clone_addr: None,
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
        trees: Mutex::default(),
        heads: Mutex::default(),
        root: Mutex::default(),
        statuses: Mutex::default(),
        repo_files: Mutex::default(),
        protected: Mutex::default(),
        branches: Mutex::default(),
        tags: Mutex::default(),
        releases: Mutex::default(),
    }
}

fn ns(name: &str, labels: &[(&str, &str)]) -> NamespaceView {
    NamespaceView {
        name: name.into(),
        labels: labels
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        contact: None,
    }
}

fn component(namespace: &str, name: &str, slugs: &[&str], shared: &[&str]) -> ComponentView {
    ComponentView {
        namespace: namespace.into(),
        name: name.into(),
        uid: format!("uid-{name}"),
        labels: BTreeMap::new(),
        deleting: false,
        finalized: false,
        created: None,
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
            tabs: Default::default(),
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
        unclaimed_writes: Mutex::default(),
        copies: Mutex::default(),
        copy_writes: Mutex::default(),
        builds: Mutex::default(),
        build_writes: Mutex::default(),
        resources: Mutex::default(),
        operations: Mutex::default(),
        operations_writes: Mutex::default(),
        operations_fail: Mutex::default(),
        panels: Mutex::default(),
        panel_writes: Mutex::default(),
    }
}

fn entry(f: &FakeForge) -> ForgeEntry<&FakeForge> {
    ForgeEntry::new(
        ForgeView {
            id: "forgejo".into(),
            host: "git.weebo.poc".into(),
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
    assert_eq!(r.ready, Some((0, 2)), "both refused");
    assert_eq!(reason_of(&s, "sneaky"), reason::NOT_A_TEAM_NAMESPACE);
    assert_eq!(reason_of(&s, "linux"), reason::LOCATION_NOT_ALLOWED);
}

/// A forge that gives no answer is asked once, not once per repository
/// (each would wait its timeout), and not again before its next poll.
#[tokio::test]
async fn a_forge_that_is_down_is_asked_once() {
    let f = forge();
    for slug in [IMAGE, FORGEJO_OP] {
        f.repo
            .lock()
            .unwrap()
            .insert(slug.into(), Err(ForgeFailure::Down("timeout".into())));
    }
    let s = store(vec![
        component("team-weebo", "weebodevimage", &[IMAGE], &[]),
        component("team-weebo", "weebo-forgejo", &[FORGEJO_OP], &[]),
    ]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 1, "{r:?}");
    assert!(r.beats.is_empty());
    let r = pass.run(at("2026-11-29T21:05:00Z")).await;
    assert_eq!(r.forge_calls, 0, "blocked until the next poll");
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
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    // RFC 0007 §10.1: one ready project; its team's readers and its share,
    // and the other teams' readers.
    assert_eq!(r.ready, Some((1, 0)));
    let bindings: usize = s
        .grants
        .lock()
        .unwrap()
        .values()
        .map(|g| g.bindings())
        .sum();
    assert_eq!(r.grants, Some(bindings as u64));
    assert!(bindings >= 2, "{bindings}");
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
    assert_eq!(
        r.grants, None,
        "rights unchanged, the gauge keeps its value"
    );
    assert!(r.errors.iter().any(|e| e.contains("rights left unchanged")));
}

/// RFC 0012 §6.3: the delay from creation is reported once, at the pass
/// that confirms the project for the first time.
#[tokio::test]
async fn the_first_confirmation_reports_its_delay_once() {
    let f = forge();
    let mut c = component("team-weebo", "weebodevimage", &[IMAGE], &[]);
    c.created = Some(at("2026-11-29T20:50:00Z"));
    let s = store(vec![c]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.ready_delays, vec![600.0]);
    let r = pass.run(at("2026-11-29T21:10:00Z")).await;
    assert!(r.ready_delays.is_empty(), "{:?}", r.ready_delays);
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
    s.unclaimed.lock().unwrap().insert(
        "forgejo.gone.repo".into(),
        ComponentSpec {
            locations: vec![],
            visibility: Visibility::default(),
            shared_with: vec![],
            tabs: BTreeMap::new(),
        },
    );
    let mirrors = Mirrors {
        source: NoMirrors,
        forge: "forgejo".into(),
    };
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], Some(mirrors));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert!(r.beats.contains(&SOURCE_FORGEJO_CR.to_owned()));
    let names: Vec<String> = s.unclaimed.lock().unwrap().keys().cloned().collect();
    assert_eq!(names, vec!["forgejo.batleforc-org.weebo-si".to_owned()]);
    // The next pass finds the same mirror: nothing is written again.
    pass.run(at("2026-11-29T21:10:00Z")).await;
    assert_eq!(*s.unclaimed_writes.lock().unwrap(), 1);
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
        destination_namespace: None,
        name: name.into(),
        namespace: namespace.into(),
        repo_urls: Vec::new(),
        project: None,
        labels: [(catalog_api::LABEL_COMPONENT.to_owned(), target.to_owned())].into(),
        annotations: Default::default(),
        sync: Some("OutOfSync".into()),
        health: Some(health.into()),
        sources: Vec::new(),
        deployed_at: None,
        images: Vec::new(),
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
    let r = pass
        .run_with(at("2026-11-29T21:00:00Z"), Some((&apps, &settings)))
        .await;
    // RFC 0008 §10.1 `catalog_checks`: counted by name and value.
    assert_eq!(
        r.checks
            .get(&("argocd".to_owned(), catalog_api::CheckValue::Todo)),
        Some(&1)
    );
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

fn object(source: Source, ns: &str, name: &str, target: &str, state: &'static str) -> ObjectView {
    ObjectView {
        source,
        namespace: ns.into(),
        name: name.into(),
        component: Some(target.into()),
        state,
    }
}

/// RFC 0007 phase 4: the CRs of angos, BatleHub and Authentik tied by
/// label become facets next to the Applications, with the `objects` check
/// in the Déploiement tab. Threat T12: a CR labelled from another team's
/// namespace (or a workspace's) is not tied. A failed list keeps the facets
/// of its source; a source off takes them away.
#[tokio::test]
async fn the_objects_check_follows_the_tied_crs() {
    use catalog_domain::objects::{FAILED, READY};
    let f = forge();
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let target = "team-weebo.weebodevimage";
    let mut objects = ObjectsRead::new();
    objects.insert(
        Source::Angos,
        Some(vec![
            object(Source::Angos, "argocd", "image", target, READY),
            object(Source::Angos, "team-mobile", "steal", target, FAILED),
            object(Source::Angos, "dev-ws-max", "ws", target, FAILED),
        ]),
    );
    objects.insert(
        Source::Authentik,
        Some(vec![object(
            Source::Authentik,
            "team-weebo",
            "sso",
            target,
            FAILED,
        )]),
    );
    let apps = [app("che-user-batleforc-test", "argocd", target, "Healthy")];
    let settings = argo();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run_all(
        at("2026-11-29T21:00:00Z"),
        Some((&apps, &settings)),
        &objects,
    )
    .await;
    let st = status_of(&s, "weebodevimage");
    let names: Vec<(Source, &str)> = st
        .facets
        .iter()
        .map(|f| (f.source, f.name.as_str()))
        .collect();
    // RFC 0017 §4.2: the facets kept are shown by name, objects included.
    assert_eq!(
        names,
        [
            (Source::Angos, "argocd/image"),
            (Source::Argocd, "che-user-batleforc-test"),
            (Source::Authentik, "sso"),
        ]
    );
    let check = st.checks.iter().find(|c| c.name == "objects").unwrap();
    assert_eq!(check.value, catalog_api::CheckValue::Todo);
    assert_eq!(check.message, "authentik sso is Failed");

    // Authentik's list fails: its facet stays; angos is turned off: gone.
    let mut failed = ObjectsRead::new();
    failed.insert(Source::Authentik, None);
    pass.run_all(
        at("2026-11-29T21:10:00Z"),
        Some((&apps, &settings)),
        &failed,
    )
    .await;
    let st = status_of(&s, "weebodevimage");
    let sources: Vec<Source> = st.facets.iter().map(|f| f.source).collect();
    assert_eq!(sources, [Source::Argocd, Source::Authentik]);
    // Every source off: no object facet, no `objects` check.
    pass.run_with(at("2026-11-29T21:20:00Z"), Some((&apps, &settings)))
        .await;
    let st = status_of(&s, "weebodevimage");
    assert_eq!(st.facets.len(), 1);
    assert!(st.checks.iter().all(|c| c.name != "objects"));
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

fn public(mut c: ComponentView) -> ComponentView {
    c.spec.visibility = Visibility::Public;
    c
}

/// §6.P.14 (equivalent) / T6: a `Public` project gets its finalizer, then
/// its copy `<namespace>.<name>`, written once; two teams, two copies;
/// back to `Team` → swept, finalizer off; deleted → copy gone first, then
/// the object; an orphan copy is swept.
#[tokio::test]
async fn public_copies_follow_the_declarations_and_their_deletion() {
    let mut f = forge();
    f.files.insert(FORGEJO_OP.to_owned(), owner("weebo"));
    let mut mobile = public(component("team-mobile", "app", &[FORGEJO_OP], &[]));
    mobile.spec.locations[0].slug = FORGEJO_OP.into();
    let s = store(vec![
        public(component("team-weebo", "app", &[IMAGE], &[])),
        component("team-weebo", "private", &[IMAGE], &[]),
    ]);
    let mut orphan = component("catalog-public", "team-gone.x", &[], &[]);
    orphan
        .labels
        .insert(LABEL_ORIGIN.into(), "published".into());
    s.copies
        .lock()
        .unwrap()
        .insert("team-gone.x".into(), orphan);
    // mobile's descriptor names weebo: refused, never published.
    s.components.lock().unwrap().push(mobile);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let copies: Vec<String> = s.copies.lock().unwrap().keys().cloned().collect();
    assert_eq!(copies, ["team-weebo.app"]);
    let copy = s.copies.lock().unwrap()["team-weebo.app"].clone();
    assert_eq!(copy.labels["catalog.weebo.io/source"], "team-weebo.app");
    assert_eq!(copy.status, status_of(&s, "app").into());
    assert!(
        s.components
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.name == "app" && c.finalized)
    );
    assert!(
        !s.components
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.name == "private" && c.finalized)
    );
    // Unchanged: not written again.
    pass.run(at("2026-11-29T21:01:00Z")).await;
    assert_eq!(*s.copy_writes.lock().unwrap(), 1);

    // Back to Team: swept, finalizer off.
    for c in s.components.lock().unwrap().iter_mut() {
        if c.name == "app" && c.namespace == "team-weebo" {
            c.spec.visibility = Visibility::Team;
        }
    }
    pass.run(at("2026-11-29T21:02:00Z")).await;
    assert!(s.copies.lock().unwrap().is_empty());
    assert!(!s.components.lock().unwrap().iter().any(|c| c.finalized));

    // Public again, then deleted from Git: the copy goes with it.
    for c in s.components.lock().unwrap().iter_mut() {
        if c.name == "app" && c.namespace == "team-weebo" {
            c.spec.visibility = Visibility::Public;
        }
    }
    pass.run(at("2026-11-29T21:03:00Z")).await;
    assert_eq!(s.copies.lock().unwrap().len(), 1);
    for c in s.components.lock().unwrap().iter_mut() {
        if c.name == "app" && c.namespace == "team-weebo" {
            c.deleting = true;
        }
    }
    pass.run(at("2026-11-29T21:04:00Z")).await;
    assert!(s.copies.lock().unwrap().is_empty());
    assert!(
        !s.components
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.name == "app" && c.namespace == "team-weebo")
    );
}

/// Two teams, a public project of the same name: two distinct copies.
#[tokio::test]
async fn two_teams_one_name_two_copies() {
    let mut f = forge();
    f.files.insert(FORGEJO_OP.to_owned(), owner("mobile"));
    let s = store(vec![
        public(component("team-weebo", "app", &[IMAGE], &[])),
        public(component("team-mobile", "app", &[FORGEJO_OP], &[])),
    ]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let copies: Vec<String> = s.copies.lock().unwrap().keys().cloned().collect();
    assert_eq!(copies, ["team-mobile.app", "team-weebo.app"]);
}

struct ImageMirror;

impl MirrorSource for ImageMirror {
    async fn list(&self) -> Result<Vec<MirrorView>, PortError> {
        Ok(vec![MirrorView {
            owner: "batleforc-org".into(),
            name: "WeeboDevImage".into(),
            clone_addr: Some("https://github.com/batleforc/WeeboDevImage.git".into()),
        }])
    }
}

/// §6.P.4 (equivalent): a project declared on GitHub gains its Forgejo
/// mirror; a commit pushed on GitHub before the mirror's pass → the mirror
/// is behind github and `mirror` is « à surveiller »; after it, « bon ».
/// T5: a location named by the descriptor that does not confirm the team
/// is not listed and gets no head call.
#[tokio::test]
async fn the_mirror_gap_follows_the_heads_of_both_forges() {
    let forgejo = forge();
    let github = FakeForge {
        repo: Mutex::new(
            [
                ("batleforc/WeeboDevImage".to_owned(), Ok(meta())),
                ("batleforc/other".to_owned(), Ok(meta())),
            ]
            .into(),
        ),
        files: [
            (
                "batleforc/WeeboDevImage".to_owned(),
                FileRead::Found(b"kind: Component\nmetadata:\n  name: x\n  annotations:\n    catalog.weebo.io/locations: github:batleforc/other\nspec: {owner: weebo}\n".to_vec()),
            ),
            ("batleforc/other".to_owned(), owner("mobile")),
        ]
        .into(),
        heads: Mutex::new([("batleforc/WeeboDevImage".to_owned(), "new".to_owned())].into()),
        ..FakeForge::default()
    };
    forgejo
        .heads
        .lock()
        .unwrap()
        .insert(IMAGE.into(), "old".into());
    let mut c = component("team-weebo", "weebodevimage", &[], &[]);
    c.spec.locations = vec![LocationRef {
        forge: "github".into(),
        slug: "batleforc/WeeboDevImage".into(),
    }];
    let s = store(vec![c]);
    let gh = ForgeEntry::new(
        ForgeView {
            id: "github".into(),
            host: "github.com".into(),
            allowed_owners: vec!["batleforc".into()],
        },
        &github,
        SignedDuration::from_mins(15),
    );
    let mirrors = Mirrors {
        source: ImageMirror,
        forge: "forgejo".into(),
    };
    let mut pass = ComponentPass::new(&s, vec![entry(&forgejo), gh], Some(mirrors));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let st = status_of(&s, "weebodevimage");
    let listed: Vec<String> = st
        .locations
        .iter()
        .map(|l| format!("{}:{}", l.forge, l.slug))
        .collect();
    assert_eq!(
        listed,
        [
            "github:batleforc/WeeboDevImage",
            "forgejo:batleforc-org/WeeboDevImage"
        ]
    );
    assert_eq!(
        st.locations[1].behind.as_deref(),
        Some("github:batleforc/WeeboDevImage")
    );
    assert_eq!(
        st.locations[1].mirror_of.as_deref(),
        Some("github:batleforc/WeeboDevImage")
    );
    let mirror = st.checks.iter().find(|k| k.name == "mirror").unwrap();
    assert_eq!(mirror.value, catalog_api::CheckValue::Watch);
    assert!(
        !github
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "head batleforc/other")
    );
    // The mirror's pass, then the next poll: « à jour ».
    forgejo
        .heads
        .lock()
        .unwrap()
        .insert(IMAGE.into(), "new".into());
    pass.run(at("2026-11-29T21:16:00Z")).await;
    let st = status_of(&s, "weebodevimage");
    assert_eq!(st.locations[1].behind, None);
    assert_eq!(
        st.checks.iter().find(|k| k.name == "mirror").unwrap().value,
        catalog_api::CheckValue::Ok
    );
    // The mirror is a location of a declared project: not unclaimed.
    assert!(s.unclaimed.lock().unwrap().is_empty());
}

mod alerts;
mod build;
mod changes;
mod deploy;
mod interfaces;
mod operations;
mod technologies;

/// RFC 0020 phase 1: the pass as the `runbook` and `branch-protection`
/// plugins see it (their code is in crates/plugins, which depends on this
/// crate; these stand-ins call the same domain providers).
struct RunbookPlugin;
impl crate::plugins::Running for RunbookPlugin {
    fn component_checks(&self, f: &crate::plugins::ComponentFacts<'_>) -> Option<Vec<Check>> {
        use catalog_domain::build::CheckProvider;
        let Some(d) = &f.status.descriptor else {
            return Some(Vec::new());
        };
        let deployed = f.status.facets.iter().any(|x| x.source == Source::Argocd);
        Some(
            catalog_domain::operations::Runbook
                .checks(&catalog_domain::operations::RunbookFacts::of(d, deployed)),
        )
    }
}
struct ProtectionPlugin;
impl crate::plugins::Running for ProtectionPlugin {
    fn component_checks(&self, f: &crate::plugins::ComponentFacts<'_>) -> Option<Vec<Check>> {
        use catalog_domain::build::CheckProvider;
        f.protected
            .map(|p| catalog_domain::self_service::BranchProtection.checks(&p))
    }
}
fn plugin(
    id: &str,
    running: Box<dyn crate::plugins::Running>,
) -> Vec<crate::plugins::PluginChecks> {
    vec![crate::plugins::PluginChecks {
        id: id.into(),
        declared: vec![id.into()],
        tabs: Vec::new(),
        running,
    }]
}
pub(super) fn runbook_plugin() -> Vec<crate::plugins::PluginChecks> {
    plugin("runbook", Box::new(RunbookPlugin))
}

/// RFC 0010 §4.2, §6.P.9: `branch-protection` follows the `protected` of
/// the head call (no other call); « à faire », then « bon » at the next
/// poll; off (decision 19), no such check at all.
#[tokio::test]
async fn branch_protection_follows_the_head_and_is_off_by_default() {
    let f = forge();
    *f.protected.lock().unwrap() = Some(false);
    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let check = |s: &Store| {
        status_of(s, "weebodevimage")
            .checks
            .into_iter()
            .find(|c| c.name == "branch-protection")
    };
    let mut off = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    off.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(check(&s), None);

    let s = store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_plugins(plugin("branch-protection", Box::new(ProtectionPlugin)));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 3, "no call beyond repo, descriptor, head");
    let c = check(&s).unwrap();
    assert_eq!(
        (c.value, c.reason.as_str()),
        (catalog_api::CheckValue::Todo, "Unprotected")
    );
    *f.protected.lock().unwrap() = Some(true);
    pass.run(at("2026-11-29T21:15:00Z")).await;
    assert_eq!(check(&s).unwrap().value, catalog_api::CheckValue::Ok);
    assert!(
        f.calls
            .lock()
            .unwrap()
            .iter()
            .all(|c| !c.contains("protection"))
    );
}

/// What the plugin answers next pass.
type Answer = Option<Vec<(String, CatalogPanelStatus)>>;
/// RFC 0020 §6.4: a plugin tab, as the pass writes it.
struct PanelPlugin(std::sync::Arc<Mutex<Answer>>);
impl crate::plugins::Running for PanelPlugin {
    fn component_panels(
        &self,
        _: &crate::plugins::ComponentFacts<'_>,
    ) -> Option<Vec<(String, CatalogPanelStatus)>> {
        self.0.lock().unwrap().clone()
    }
}

fn panel(body: &str) -> CatalogPanelStatus {
    CatalogPanelStatus {
        blocks: vec![catalog_api::panel::PanelBlock {
            kind: catalog_api::panel::BlockKind::Text,
            title: None,
            body: Some(body.into()),
            items: Vec::new(),
            columns: Vec::new(),
            rows: Vec::new(),
            checks: Vec::new(),
        }],
        ..CatalogPanelStatus::default()
    }
}

/// RFC 0020 §6.4: written once and on change only, an undeclared tab
/// refused, a silent plugin keeps its panel, a plugin gone sweeps it; the
/// team reads every panel, `tabs.<plugin>.<tab>` shares one by name.
#[tokio::test]
async fn plugin_panels_are_written_on_change_and_swept() {
    let f = forge();
    let mut c = component("team-weebo", "weebodevimage", &[IMAGE], &["mobile"]);
    c.spec.tabs.insert(
        "fake.onglet".into(),
        catalog_api::TabSpec {
            visibility: None,
            shared_with: vec!["mobile".into()],
        },
    );
    let s = store(vec![c]);
    let says = std::sync::Arc::new(Mutex::new(Some(vec![
        ("onglet".to_owned(), panel("un")),
        ("autre".to_owned(), panel("refusé")),
    ])));
    let plugins = || {
        vec![crate::plugins::PluginChecks {
            id: "fake".into(),
            declared: Vec::new(),
            tabs: vec!["onglet".into()],
            running: Box::new(PanelPlugin(says.clone())),
        }]
    };
    let mut pass =
        ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>).with_plugins(plugins());
    let r = pass.run(at("2026-12-04T10:00:00Z")).await;
    let key = (
        "team-weebo".to_owned(),
        "weebodevimage.fake.onglet".to_owned(),
    );
    assert_eq!(s.panels.lock().unwrap().keys().collect::<Vec<_>>(), [&key]);
    assert_eq!(r.plugins["fake"].refused.get("undeclared-tab"), Some(&1));
    let g = s.grants.lock().unwrap()["team-weebo"].clone();
    assert!(!g.panel_readers.is_empty());
    assert_eq!(
        g.panel_shares
            .iter()
            .map(|p| (p.key.as_str(), p.panel.as_str()))
            .collect::<Vec<_>>(),
        [("fake.onglet", "weebodevimage.fake.onglet")]
    );

    pass.run(at("2026-12-04T10:15:00Z")).await;
    assert_eq!(*s.panel_writes.lock().unwrap(), 1, "unchanged: not written");

    *says.lock().unwrap() = None;
    pass.run(at("2026-12-04T10:30:00Z")).await;
    assert!(s.panels.lock().unwrap().contains_key(&key), "silent: kept");

    drop(pass);
    let mut off = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    off.run(at("2026-12-04T10:45:00Z")).await;
    assert!(s.panels.lock().unwrap().is_empty(), "plugin off: swept");
    assert!(
        s.grants.lock().unwrap()["team-weebo"]
            .panel_readers
            .is_empty()
    );
}
