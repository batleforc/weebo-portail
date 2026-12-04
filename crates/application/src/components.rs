//! The declared projects (RFC 0007 phase 2): each `Component` of a team
//! namespace gets its status from its forges, each team namespace gets its
//! read rights, and the mirrors no team declared land in
//! `catalog-unclaimed`.
//!
//! Phase 3: the locations a project gains beyond its declaration (mirrors,
//! descriptor annotations), the `mirror` check, and the public copy of a
//! `Public` project in `catalog-public`, with its finalizer and sweep.
//!
//! RFC 0008 phase 3 (`build`): the statuses of the head commit, the `ci`
//! and `lint` checks in a `CatalogBuild` per project and per brick, and who
//! reads them (`spec.tabs`).
//!
//! RFC 0008 phase 4 (`interfaces`): the `kind: API` of the descriptor,
//! their definitions read by a `$text` relative path (never a URL), the
//! hosts of the tied `IngressRoute`s, `api-spec` and `api-exposure`.
//! Phase 5 (`operations`): one `CatalogOperations` per project, the link
//! of its supervision, read like the Build tab (`tabs.operations`).
//!
//! A forge is read at its own cadence (`poll`), never more: between two
//! polls the answers come from a cache. A location first seen between two
//! polls (a new declaration) is read once, then waits for the next poll.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use catalog_api::{
    CatalogBuildStatus, CatalogOperationsStatus, CatalogPanelStatus, Check, CheckSummary,
    ComponentSpec, ComponentStatus, Condition, DeployState, DeployStateReason, DeployVia, Facet,
    LABEL_ORIGIN, LABEL_WORKSPACE_NAMESPACE, LocationRef, ResourceStatus, SOURCE_FORGEJO_CR,
    Source, TabTarget, reason,
};
use catalog_domain::build::{StatusBody, StatusWriter, Tab, tab_access, wider_warning};
use catalog_domain::component::{
    Confirmation, ForgeView, LocationRead, MirrorView, NamespaceGrants, PanelShare, RepoMeta,
    UserView, allowed, attach, build_grants, candidates, confirm, copy_name, discovered, evaluate,
    grants, mirror_check, mirror_links, published, team_of,
};
pub use catalog_domain::deploy::TagPage;
use catalog_domain::deploy::{
    ForgeKind, Track, argocd_check, argocd_facets, artefacts, by_tag, compare_url, project_repos,
    project_source, repo_key, select_facets, state, track,
};
use catalog_domain::descriptor::Hints;
use catalog_domain::interfaces::RouteView;
use catalog_domain::objects::{ObjectView, object_facets, objects_check};
use catalog_domain::slug::Slug;
use catalog_domain::technologies::{
    Files, RUNTIME_EOL, RUNTIME_PINNED, collect, runtime_eol, runtime_pinned,
    tree::{self, TreeEntry},
};
use catalog_domain::{ApplicationView, ArgocdSettings};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use crate::PortError;
use crate::plugins::{ComponentFacts, PluginChecks, PluginReport};
use crate::technologies::{EolSource, NoEol, Technologies};

mod alerts;
mod build;
mod changes;
mod interfaces;
mod operations;
mod panels;
pub use alerts::{AlertSourceReport, AlertsSettings};
pub use build::BuildSettings;
pub use operations::{OperationsSettings, OperationsWant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamespaceView {
    pub name: String,
    pub labels: BTreeMap<String, String>,
    /// RFC 0018 §6.2: its `platform.weebo.io/contact` annotation, cleaned
    /// (`operations::contact_of`).
    pub contact: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentView {
    pub namespace: String,
    pub name: String,
    pub uid: String,
    pub labels: BTreeMap<String, String>,
    pub spec: ComponentSpec,
    pub status: Option<ComponentStatus>,
    /// `metadata.deletionTimestamp` is set: it waits for its finalizers.
    pub deleting: bool,
    /// It carries `catalog.weebo.io/public-copy` (the operator's finalizer).
    pub finalized: bool,
    /// `metadata.creationTimestamp` (RFC 0012 §6.3).
    pub created: Option<Timestamp>,
}

/// The catalog's projects and rights in the apiserver.
pub trait ComponentStore {
    fn namespaces(&self) -> impl Future<Output = Result<Vec<NamespaceView>, PortError>> + Send;
    fn components(&self) -> impl Future<Output = Result<Vec<ComponentView>, PortError>> + Send;
    fn write_status(
        &self,
        component: &ComponentView,
        status: &ComponentStatus,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn users(&self) -> impl Future<Output = Result<Vec<UserView>, PortError>> + Send;
    fn teams(&self) -> impl Future<Output = Result<BTreeSet<String>, PortError>> + Send;
    /// Makes the operator's Roles and RoleBindings of `namespace` exactly
    /// `grants`: applies what is missing, deletes the rest. `owners` maps a
    /// shared component to its uid (owner reference, same namespace).
    fn apply_grants(
        &self,
        namespace: &str,
        grants: &NamespaceGrants,
        owners: &BTreeMap<String, String>,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// The discovered `Component`s of `catalog-unclaimed`, by name.
    fn discovered(
        &self,
    ) -> impl Future<Output = Result<Vec<(String, ComponentSpec)>, PortError>> + Send;
    fn apply_discovered(
        &self,
        name: &str,
        spec: &ComponentSpec,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete_discovered(&self, name: &str) -> impl Future<Output = Result<(), PortError>> + Send;
    /// The public copies of `catalog-public` (label `origin: published`).
    fn published(&self) -> impl Future<Output = Result<Vec<ComponentView>, PortError>> + Send;
    /// Writes the copy `name` of `source` (`<namespace>.<name>`): its spec
    /// and status only, no annotation, no owner reference (RFC 0007 §5.5).
    fn apply_published(
        &self,
        name: &str,
        source: &str,
        spec: &ComponentSpec,
        status: &ComponentStatus,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete_published(&self, name: &str) -> impl Future<Output = Result<(), PortError>> + Send;
    /// Adds (`on`) or removes the operator's finalizer on a declaration.
    fn set_finalizer(
        &self,
        component: &ComponentView,
        on: bool,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// Every `CatalogBuild` this operator wrote, in every namespace.
    fn builds(&self) -> impl Future<Output = Result<Vec<BuildView>, PortError>> + Send;
    fn apply_build(&self, build: &BuildWant) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete_build(
        &self,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// The bricks (`Resource`) of the two catalog namespaces and their status.
    fn resources(
        &self,
    ) -> impl Future<Output = Result<Vec<BuildView<ResourceStatus>>, PortError>> + Send;
    fn write_resource_status(
        &self,
        namespace: &str,
        name: &str,
        status: &ResourceStatus,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// Every `CatalogOperations` this operator wrote (RFC 0008 phase 5).
    fn operations(
        &self,
    ) -> impl Future<Output = Result<Vec<BuildView<CatalogOperationsStatus>>, PortError>> + Send;
    fn apply_operations(
        &self,
        want: &OperationsWant,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete_operations(
        &self,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// Every `CatalogPanel` this operator wrote (RFC 0020 §6.4).
    fn panels(
        &self,
    ) -> impl Future<Output = Result<Vec<BuildView<CatalogPanelStatus>>, PortError>> + Send;
    fn apply_panel(&self, want: &PanelWant) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete_panel(
        &self,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// By namespace: `(component, <plugin>.<tab>, panel, teams)` to share.
type PanelShares = BTreeMap<String, Vec<(String, String, String, Vec<String>)>>;

/// A `CatalogPanel` to write (RFC 0020 §6.4): in its component's namespace,
/// named `<component>.<plugin>.<tab>`, owned by the `Component`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelWant {
    pub namespace: String,
    pub name: String,
    pub target: TabTarget,
    pub plugin: String,
    pub tab: String,
    pub status: CatalogPanelStatus,
    /// `(name, uid)` of the `Component`.
    pub owner: (String, String),
}

/// An object of the catalog as listed: where it is and its status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildView<S = CatalogBuildStatus> {
    pub namespace: String,
    pub name: String,
    pub status: Option<S>,
}

/// A `CatalogBuild` to write (RFC 0008 §4.2): in its target's team
/// namespace with an owner reference to it, or, for a brick and a public
/// copy, elsewhere with the label and the sweep (correction V2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildWant {
    pub namespace: String,
    pub name: String,
    pub target: TabTarget,
    pub status: CatalogBuildStatus,
    /// `(name, uid)` of the `Component` it belongs to, same namespace.
    pub owner: Option<(String, String)>,
}

/// Why a forge gave no useful answer. Never carries a credential: an HTTP
/// code or a transport class only (threat T10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForgeFailure {
    /// `404`/`401` on the repository, `3xx`, `5xx`, an unusable answer.
    Unreachable(String),
    /// No HTTP answer at all (timeout, transport): the forge is down, not
    /// one repository.
    Down(String),
    /// `403` without an exhausted quota: on the statuses, a permission the
    /// GitHub App lacks (`ForgePermissionMissing`, RFC 0008 §4.3); anywhere
    /// else, unreachable.
    Forbidden,
    /// `429`, or `403` with an exhausted quota: wait, then retry.
    Quota { retry_after_secs: Option<u64> },
}

/// The `catalog-info.yaml` of a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRead {
    Absent,
    Found(Vec<u8>),
    TooLarge,
}

/// The head commit of a branch, and whether the forge protects it: the
/// `protected` field the three forges already answer on that call (RFC
/// 0010 §6.1, decision 18); `None` when the answer lacks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchHead {
    pub commit: String,
    pub protected: Option<bool>,
}

/// A repository's tree at a commit (RFC 0014 §6.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeRead {
    Listed(Vec<TreeEntry>),
    /// Past the forge's or our bounds: the root files only.
    TooLarge,
}

/// A tree, and the pages it took (each one a call, `forge_calls`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeAnswer {
    pub read: TreeRead,
    pub pages: u32,
}

/// One forge, read only (threat T11): `GET`s of a repository, its branch,
/// its descriptor, its tree and some of its files at a commit, the
/// statuses of a commit, nothing else (and, for a GitHub App, the creation
/// of its read-only installation token).
pub trait Forge {
    fn repo(&self, slug: &Slug) -> impl Future<Output = Result<RepoMeta, ForgeFailure>> + Send;
    fn descriptor(
        &self,
        slug: &Slug,
        branch: &str,
    ) -> impl Future<Output = Result<FileRead, ForgeFailure>> + Send;
    fn head(
        &self,
        slug: &Slug,
        branch: &str,
    ) -> impl Future<Output = Result<BranchHead, ForgeFailure>> + Send;
    /// A file for the technologies at commit `rev` (RFC 0014 §6.2): a
    /// [`RepoPath`](catalog_domain::interfaces::RepoPath) chosen by
    /// [`tree::filter`], 64 KiB at most.
    fn tech_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &catalog_domain::interfaces::RepoPath,
    ) -> impl Future<Output = Result<FileRead, ForgeFailure>> + Send;
    /// The tree at commit `rev`, recursive, within a bounded number of
    /// pages per forge; the next page is built by us, never followed.
    fn tree(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> impl Future<Output = Result<TreeAnswer, ForgeFailure>> + Send;
    /// The answers about the statuses of commit `rev` (RFC 0008 §5.3,
    /// §6.4), bounded; the pass parses them (links on the forge's host
    /// only, threat T7). Never a log (threat T10).
    fn commit_statuses(
        &self,
        slug: &Slug,
        rev: &str,
    ) -> impl Future<Output = Result<Vec<StatusBody>, ForgeFailure>> + Send;
    /// A file of the repository at commit `rev`, for a `$text` relative
    /// (RFC 0008 §5.3): only a [`RepoPath`], so never a URL nor a path out
    /// of the repository (threat T4); 1 MiB at most.
    fn repo_file(
        &self,
        slug: &Slug,
        rev: &str,
        path: &catalog_domain::interfaces::RepoPath,
    ) -> impl Future<Output = Result<FileRead, ForgeFailure>> + Send;
    /// The first page of the repository's tags (RFC 0017 §6.2), reduced to
    /// `(tag, commit)` and kept so under its ETag; `403` is `Forbidden`.
    fn tags(&self, slug: &Slug) -> impl Future<Output = Result<TagPage, ForgeFailure>> + Send;
    /// The body of the release of `tag` (RFC 0017 §6.2), 64 KiB of answer
    /// at most; `None`: no such release (`404`), or too large. `tag` must
    /// pass `tag_ok` and enters the path as one encoded segment (T9).
    fn release(
        &self,
        slug: &Slug,
        tag: &str,
    ) -> impl Future<Output = Result<Option<String>, ForgeFailure>> + Send;
}

/// The `IngressRoute`s of the cluster (RFC 0008 §6.5), read with the
/// operator's account.
pub trait RouteSource {
    fn list(&self) -> impl Future<Output = Result<Vec<RouteView>, PortError>> + Send;
}

/// The `forgejo-cr` source: the `ForgejoRepository` objects.
pub trait MirrorSource {
    fn list(&self) -> impl Future<Output = Result<Vec<MirrorView>, PortError>> + Send;
}

/// A configured forge and its cache.
pub struct ForgeEntry<F> {
    pub view: ForgeView,
    pub client: F,
    pub poll: SignedDuration,
    last_poll: Option<Timestamp>,
    /// Set on a quota answer: no call before.
    blocked_until: Option<Timestamp>,
    /// `(slug, team)` → answer of the current poll.
    cache: BTreeMap<(String, String), LocationRead>,
    /// The last finished poll had no failure: the forge beats.
    healthy: bool,
    /// `(slug, head commit)` → its root files: a commit never changes, so
    /// they are read again only when the head moves (RFC 0008 §6.6).
    files: BTreeMap<(String, String), Files>,
    /// `(slug, head commit)` → which files to read and whether the tree was
    /// too large (RFC 0014 §6.2), kept apart from `files`: a read stopped
    /// by a quota after the tree resumes without listing it again.
    trees: BTreeMap<(String, String), (tree::Selection, bool)>,
    /// `(slug, head commit)` → its statuses, read again at each poll: they
    /// change while the commit does not.
    statuses: BTreeMap<(String, String), build::StatusRead>,
    /// `slug` → `(default branch, head)` of a global brick's repository,
    /// read without a team to confirm (RFC 0008 §4.2).
    heads: BTreeMap<String, (String, String)>,
    /// `(slug, head, path, type)` → whether that definition is readable: a
    /// commit never changes, so it is read again only when the head moves.
    definitions: BTreeMap<interfaces::DefKey, catalog_api::SpecState>,
    /// RFC 0017 §4.2: `(slug, branch)` → the head of a ref an Application
    /// follows, read at the forge's poll.
    refs: BTreeMap<(String, String), RefHead>,
    /// RFC 0017 §6.2: `slug` → its first page of tags, read at the poll.
    tags: BTreeMap<String, TagsRead>,
    /// RFC 0017 §4.2: `(slug, commit)` → its `CHANGELOG.md`, and `(slug,
    /// tag, commit)` → its release; a commit never changes.
    changelogs: BTreeMap<(String, String), changes::ChangelogRead>,
    releases: BTreeMap<(String, String, String), Option<catalog_api::ChangeSection>>,
    /// Its kind and configured base URL: where a compare link points
    /// (RFC 0017 §4.2); `None`, no link.
    web: Option<(ForgeKind, String)>,
}

impl<F> ForgeEntry<F> {
    pub fn new(view: ForgeView, client: F, poll: SignedDuration) -> Self {
        Self {
            view,
            client,
            poll,
            last_poll: None,
            blocked_until: None,
            cache: BTreeMap::new(),
            healthy: false,
            files: BTreeMap::new(),
            trees: BTreeMap::new(),
            statuses: BTreeMap::new(),
            heads: BTreeMap::new(),
            definitions: BTreeMap::new(),
            refs: BTreeMap::new(),
            tags: BTreeMap::new(),
            changelogs: BTreeMap::new(),
            releases: BTreeMap::new(),
            web: None,
        }
    }

    /// The forge's kind and configured `base_url`, for the compare links
    /// (never the URL a forge answers, threat T5 of RFC 0017).
    #[must_use]
    pub fn with_web(mut self, kind: ForgeKind, base_url: impl Into<String>) -> Self {
        self.web = Some((kind, base_url.into()));
        self
    }
}

/// The head of a tracked ref, as this pass knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RefHead {
    Commit(String),
    /// `404`: no such branch, so a tag (« épinglée »), not a failure.
    Missing,
    /// The forge did not answer (or waits): `Unknown`.
    NotRead,
}

/// A repository's tags, as this pass knows them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TagsRead {
    Page(TagPage),
    /// `403`: `TagsForbidden`.
    Forbidden,
    /// The forge did not answer (or waits): `Unknown`.
    NotRead,
}

/// Most tracked refs read per project and pass (RFC 0017 §4.2, T4).
const MAX_TRACKED_REFS: usize = 4;

/// The mirrors source and the forge id its repositories live on.
pub struct Mirrors<M> {
    pub source: M,
    pub forge: String,
}

/// What the forges of one pass have done: which were due, which repository
/// each read for which team, which failed.
struct Poll {
    due: Vec<bool>,
    used: Vec<BTreeSet<(String, String)>>,
    failed: Vec<bool>,
    /// `(slug, head)` whose root files this pass used.
    files_used: Vec<BTreeSet<(String, String)>>,
    /// `(slug, head)` whose statuses, and `slug` whose head, it used.
    statuses_used: Vec<BTreeSet<(String, String)>>,
    heads_used: Vec<BTreeSet<String>>,
    /// The definitions this pass used.
    defs_used: Vec<BTreeSet<interfaces::DefKey>>,
    /// `(slug, branch)` whose tracked head it used (RFC 0017).
    refs_used: Vec<BTreeSet<(String, String)>>,
    /// `slug` whose tags it used (RFC 0017 §6.2).
    tags_used: Vec<BTreeSet<String>>,
    /// The changelogs and releases it used (RFC 0017 §4.2, T6).
    changelogs_used: Vec<BTreeSet<(String, String)>>,
    releases_used: Vec<BTreeSet<(String, String, String)>>,
}

/// The CRs of the other bricks listed this pass (RFC 0007 phase 4): one
/// key per source on, `None` when its list failed.
pub type ObjectsRead = BTreeMap<Source, Option<Vec<ObjectView>>>;

/// The CRs of one brick (`angos`, `batlehub`, `authentik`), read with the
/// operator's account, cluster-wide.
pub trait ObjectSource {
    fn source(&self) -> Source;
    fn list(&self) -> impl Future<Output = Result<Vec<ObjectView>, PortError>> + Send;
}

/// A copy to keep: its source (`<namespace>.<name>`), spec and status.
type Wanted = BTreeMap<String, (String, ComponentSpec, ComponentStatus)>;

#[derive(Debug, Default)]
pub struct ComponentReport {
    /// Sources and forges that beat this pass (`forgejo-cr`, forge ids).
    pub beats: Vec<String>,
    pub errors: Vec<String>,
    /// Forge calls made (the cadence is checked on it).
    pub forge_calls: usize,
    /// Seconds from creation to this pass, for each project confirmed for
    /// the first time: its descriptor read (RFC 0012 §6.3).
    pub ready_delays: Vec<f64>,
    /// RFC 0019 §10.1: each alert source of this pass.
    pub alerts: Vec<AlertSourceReport>,
    /// RFC 0007 §10.1 `catalog_components{ready}`: the declared projects,
    /// ready and not; `None` when they were not listed.
    pub ready: Option<(u64, u64)>,
    /// RFC 0008 §10.1 `catalog_checks{check,value}`: the projects per check
    /// name and value (names are the operator's own, a closed set).
    pub checks: BTreeMap<(String, catalog_api::CheckValue), u64>,
    /// RFC 0007 §10.1 `catalog_grants`: the `RoleBinding`s wanted; `None`
    /// when the rights were left unchanged.
    pub grants: Option<u64>,
    /// RFC 0008 §10.1 `catalog_eol_up` and `catalog_eol_last_sync_seconds`:
    /// the last read of the end-of-life source, and its last success.
    /// `None` while the feature is off or nothing was read yet.
    pub eol: Option<(bool, Option<Timestamp>)>,
    /// RFC 0017 §10.1 `catalog_deployments{state}`: the Applications of
    /// the projects per state; `None` when not judged this pass.
    pub deployments: Option<BTreeMap<DeployState, u64>>,
    /// RFC 0017 §10.1 `catalog_changelog_reads_total{result}`: `read`,
    /// `cached`, `absent`, `unreadable`.
    pub changelog_reads: BTreeMap<&'static str, u64>,
    /// RFC 0020 §6.9: each enabled plugin asked this pass.
    pub plugins: BTreeMap<String, PluginReport>,
}

pub struct ComponentPass<S, F, M, E = NoEol> {
    store: S,
    forges: Vec<ForgeEntry<F>>,
    mirrors: Option<Mirrors<M>>,
    /// `[features.technologies]` (RFC 0008 phase 2); `None`: off, nothing
    /// is read and nothing is left in the status.
    technologies: Option<Technologies<E>>,
    /// `[features.build]` (RFC 0008 phase 3); `None`: off, every
    /// `CatalogBuild` and Build right is swept (§6.6).
    build: Option<BuildSettings>,
    /// `[features.interfaces]` (RFC 0008 phase 4); off: nothing is read
    /// and nothing is left in the status.
    interfaces: bool,
    /// `[features.operations]` (RFC 0008 phase 5); `None`: off, every
    /// `CatalogOperations` and Exploitation right is swept.
    operations: Option<OperationsSettings>,
    /// RFC 0020 §6.5: the enabled plugins, asked for each component's
    /// checks (`runbook` and `branch-protection` among them).
    plugins: Vec<PluginChecks>,
    /// RFC 0018 §6.2: the installed CRD knows `status.contact`; off, no
    /// contact is written (a pruned field would rewrite every pass).
    contact: bool,
    /// `[features.alerts]` (RFC 0019); `None`: off, no alert field is
    /// written (a pass removes them all).
    alerts: Option<AlertsSettings>,
    /// What the sources gave, read before this pass (`set_alert_reads`).
    alert_reads: Vec<crate::alerts::SourceRead>,
    /// RFC 0017 §4.3: the installed CRD knows `status.facetsOmitted`; off,
    /// facets carry no version nor state (a pruned field would rewrite
    /// every pass).
    deployments: bool,
}

/// The tab object of a brick, by its name (`resource.<name>`).
fn is_brick(name: &str) -> bool {
    name.strip_prefix(catalog_api::TargetKind::Resource.prefix())
        .is_some_and(|rest| rest.starts_with('.'))
}

/// A facet without what RFC 0017 adds: an old CRD would prune it.
fn without_deployment(f: &mut Facet) {
    f.revision = None;
    f.deployed_at = None;
    f.via = None;
    f.state = None;
    f.state_reason = None;
    f.tracked_ref = None;
    f.pinned = false;
    f.compare_url = None;
    f.deployed = None;
    f.newer_tags = Vec::new();
    f.mixed = false;
}

/// The forge did not answer this pass: « état inconnu », the ref the
/// previous pass found kept (like the Build's `Fresh::Kept`).
fn unknown(f: &mut Facet, previous: Option<&Facet>) {
    f.state = Some(DeployState::Unknown);
    f.state_reason = None;
    f.compare_url = None;
    if let Some(p) = previous {
        f.tracked_ref.clone_from(&p.tracked_ref);
        f.pinned = p.pinned;
        // Path 2: the version found before, said « état inconnu ».
        if f.via.is_none() && matches!(p.via, Some(DeployVia::Image | DeployVia::Chart)) {
            f.via = p.via;
            f.deployed.clone_from(&p.deployed);
            f.mixed = p.mixed;
        }
    }
}

fn not_comparable(f: &mut Facet, why: DeployStateReason) {
    f.state = Some(DeployState::NotComparable);
    f.state_reason = Some(why);
}

fn quota_wait(poll: SignedDuration, retry: Option<u64>) -> SignedDuration {
    retry
        .and_then(|s| i64::try_from(s).ok())
        .map_or(poll, SignedDuration::from_secs)
}

/// Transition times survive while a condition keeps its status.
fn carry_times(new: &mut ComponentStatus, old: Option<&ComponentStatus>, now: Timestamp) {
    for c in &mut new.conditions {
        let kept = old
            .and_then(|o| {
                o.conditions
                    .iter()
                    .find(|p| p.type_ == c.type_ && p.status == c.status)
            })
            .and_then(|p| p.last_transition_time.clone());
        c.last_transition_time = Some(kept.unwrap_or_else(|| now.to_string()));
    }
}

impl<S, F, M> ComponentPass<S, F, M, NoEol> {
    pub fn new(store: S, forges: Vec<ForgeEntry<F>>, mirrors: Option<Mirrors<M>>) -> Self {
        Self {
            store,
            forges,
            mirrors,
            technologies: None,
            build: None,
            interfaces: false,
            operations: None,
            plugins: Vec::new(),
            contact: true,
            alerts: None,
            alert_reads: Vec::new(),
            deployments: true,
        }
    }
}

impl<S, F, M, E> ComponentPass<S, F, M, E> {
    /// Turns the technologies on (RFC 0008 phase 2), or keeps them off
    /// (`None`) with the source's type fixed.
    pub fn with_technologies<E2>(
        self,
        technologies: Option<Technologies<E2>>,
    ) -> ComponentPass<S, F, M, E2> {
        ComponentPass {
            store: self.store,
            forges: self.forges,
            mirrors: self.mirrors,
            technologies,
            build: self.build,
            interfaces: self.interfaces,
            operations: self.operations,
            plugins: self.plugins,
            contact: self.contact,
            alerts: self.alerts,
            alert_reads: self.alert_reads,
            deployments: self.deployments,
        }
    }

    /// Writes the versions and states of the Applications (RFC 0017), or
    /// not: an old CRD.
    pub fn with_deployments(mut self, on: bool) -> Self {
        self.deployments = on;
        self
    }

    /// The enabled plugins (RFC 0020); none: no plugin check, the ones of
    /// a plugin turned off leave the statuses at the next pass.
    pub fn with_plugins(mut self, plugins: Vec<PluginChecks>) -> Self {
        self.plugins = plugins;
        self
    }

    /// Turns the alerts on (RFC 0019), or keeps them off. Needs the
    /// Exploitation tab: the alerts live in its object.
    pub fn with_alerts(mut self, alerts: Option<AlertsSettings>) -> Self {
        self.alerts = alerts;
        self
    }

    /// What the alert sources gave, for the next pass (read in parallel
    /// before it, RFC 0019 §4.2).
    pub fn set_alert_reads(&mut self, reads: Vec<crate::alerts::SourceRead>) {
        self.alert_reads = reads;
    }

    /// Writes the team's contact (RFC 0018), or not: an old CRD.
    pub fn with_contact(mut self, on: bool) -> Self {
        self.contact = on;
        self
    }

    /// Turns the Interfaces tab on (RFC 0008 phase 4), or keeps it off.
    pub fn with_interfaces(mut self, on: bool) -> Self {
        self.interfaces = on;
        self
    }

    /// Turns the Exploitation tab on (RFC 0008 phase 5), or keeps it off.
    pub fn with_operations(mut self, operations: Option<OperationsSettings>) -> Self {
        self.operations = operations;
        self
    }

    /// Turns the Build tab on (RFC 0008 phase 3), or keeps it off (`None`).
    pub fn with_build(mut self, build: Option<BuildSettings>) -> Self {
        self.build = build;
        self
    }
}

impl<S: ComponentStore, F: Forge, M: MirrorSource, E: EolSource> ComponentPass<S, F, M, E> {
    /// A pass without the Argo CD Applications: facets and checks keep
    /// their last state.
    pub async fn run(&mut self, now: Timestamp) -> ComponentReport {
        self.run_with(now, None).await
    }

    /// A pass. `deployments` is what the `argocd` source listed this pass
    /// (RFC 0008 phase 1); `None` when it failed: the facets and checks
    /// read before are kept, like the last state of a forge.
    pub async fn run_with(
        &mut self,
        now: Timestamp,
        deployments: Option<(&[ApplicationView], &ArgocdSettings)>,
    ) -> ComponentReport {
        self.run_all(now, deployments, &ObjectsRead::new()).await
    }

    /// A pass with the CRs of the other bricks (RFC 0007 phase 4): each
    /// source on is a key of `objects`, `None` when its list failed.
    pub async fn run_all(
        &mut self,
        now: Timestamp,
        deployments: Option<(&[ApplicationView], &ArgocdSettings)>,
        objects: &ObjectsRead,
    ) -> ComponentReport {
        self.run_full(now, deployments, objects, None).await
    }

    /// A pass with the `IngressRoute`s listed this pass (RFC 0008 phase
    /// 4); `None`: not listed (failed), the exposed hosts keep their last
    /// state.
    pub async fn run_full(
        &mut self,
        now: Timestamp,
        deployments: Option<(&[ApplicationView], &ArgocdSettings)>,
        objects: &ObjectsRead,
        routes: Option<&[RouteView]>,
    ) -> ComponentReport {
        let mut report = ComponentReport::default();
        let mut poll = Poll {
            due: self
                .forges
                .iter()
                .map(|f| f.last_poll.is_none_or(|t| now.duration_since(t) >= f.poll))
                .collect(),
            used: vec![BTreeSet::new(); self.forges.len()],
            failed: vec![false; self.forges.len()],
            files_used: vec![BTreeSet::new(); self.forges.len()],
            statuses_used: vec![BTreeSet::new(); self.forges.len()],
            heads_used: vec![BTreeSet::new(); self.forges.len()],
            defs_used: vec![BTreeSet::new(); self.forges.len()],
            refs_used: vec![BTreeSet::new(); self.forges.len()],
            tags_used: vec![BTreeSet::new(); self.forges.len()],
            changelogs_used: vec![BTreeSet::new(); self.forges.len()],
            releases_used: vec![BTreeSet::new(); self.forges.len()],
        };
        if deployments.is_some() && self.deployments {
            report.deployments = Some(BTreeMap::new());
        }

        let namespaces = match self.store.namespaces().await {
            Ok(n) => n,
            Err(e) => {
                report.errors.push(format!("namespaces: {e}"));
                return report;
            }
        };
        let labels: BTreeMap<&str, &BTreeMap<String, String>> = namespaces
            .iter()
            .map(|n| (n.name.as_str(), &n.labels))
            .collect();
        let contacts: BTreeMap<&str, Option<String>> = namespaces
            .iter()
            .map(|n| (n.name.as_str(), n.contact.clone()))
            .collect();
        let teams = self.store.teams().await;
        let users = self.store.users().await;
        let known = match &teams {
            Ok(t) => t.clone(),
            Err(e) => {
                report.errors.push(format!("teams: {e}"));
                BTreeSet::new()
            }
        };
        let components = match self.store.components().await {
            Ok(c) => c,
            Err(e) => {
                report.errors.push(format!("components: {e}"));
                return report;
            }
        };
        let mut ready_count: (u64, u64) = (0, 0);
        let views: Vec<ForgeView> = self.forges.iter().map(|f| f.view.clone()).collect();
        // Listed once: the mirror relations (phase 3) and the discovered
        // projects both come from it.
        let mirrors = match &self.mirrors {
            Some(m) => Some(m.source.list().await),
            None => None,
        };
        let links = match (&self.mirrors, &mirrors) {
            (Some(m), Some(Ok(list))) => mirror_links(&m.forge, list, &views),
            _ => Vec::new(),
        };

        // The CatalogBuilds written before: kept when a forge does not
        // answer, and swept when no longer wanted.
        let existing_builds = match self.store.builds().await {
            Ok(b) => Some(b),
            Err(e) => {
                report.errors.push(format!("catalog builds: {e}"));
                None
            }
        };
        let previous_builds: BTreeMap<(String, String), CatalogBuildStatus> = existing_builds
            .iter()
            .flatten()
            .filter_map(|b| Some(((b.namespace.clone(), b.name.clone()), b.status.clone()?)))
            .collect();
        let existing_operations = match self.store.operations().await {
            Ok(o) => Some(o),
            Err(e) => {
                report.errors.push(format!("catalog operations: {e}"));
                None
            }
        };
        let mut operations: Vec<OperationsWant> = Vec::new();
        let existing_panels = if self.plugins.iter().any(|p| !p.tabs.is_empty()) {
            match self.store.panels().await {
                Ok(p) => Some(p),
                Err(e) => {
                    report.errors.push(format!("catalog panels: {e}"));
                    None
                }
            }
        } else {
            // No plugin tab: whatever was written is swept, if listable.
            self.store.panels().await.ok()
        };
        let mut panels: Vec<PanelWant> = Vec::new();
        // `(namespace, name prefix)` of a plugin that gave no answer.
        let mut kept_panels: Vec<(String, String)> = Vec::new();
        let mut panel_shares: PanelShares = BTreeMap::new();
        let mut operations_shares: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        let mut builds: Vec<BuildWant> = Vec::new();
        let mut build_shares: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        let mut ready: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        let mut uids: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut declared: BTreeSet<(String, String)> = BTreeSet::new();
        let mut wanted: Wanted = BTreeMap::new();
        let mut unpublish: Vec<(&ComponentView, Option<String>)> = Vec::new();
        for c in components
            .iter()
            .filter(|c| !c.labels.contains_key(LABEL_ORIGIN))
        {
            // Being deleted: its copy goes first, then the finalizer lets
            // it go (RFC 0007 §6.2). Nothing else is done for it.
            if c.deleting {
                if c.finalized {
                    let gone = match copy_name(&c.namespace, &c.name) {
                        Some(name) => self.store.delete_published(&name).await,
                        None => Ok(()),
                    };
                    let done = match gone {
                        Ok(()) => self.store.set_finalizer(c, false).await,
                        Err(e) => Err(e),
                    };
                    if let Err(e) = done {
                        report
                            .errors
                            .push(format!("finalizer of {}/{}: {e}", c.namespace, c.name));
                    }
                }
                continue;
            }
            let team = labels.get(c.namespace.as_str()).and_then(|l| team_of(l));
            let mut reads: BTreeMap<LocationRef, LocationRead> = BTreeMap::new();
            if let Some(team) = team {
                declared.extend(
                    c.spec
                        .locations
                        .iter()
                        .map(|l| (l.forge.clone(), l.slug.to_lowercase())),
                );
                // Nothing is asked of a forge unless every location is allowed.
                let slugs: Option<Vec<Slug>> = c
                    .spec
                    .locations
                    .iter()
                    .map(|l| allowed(l, &views).ok())
                    .collect();
                if let Some(slugs) = slugs {
                    let pairs: Vec<(LocationRef, Slug)> =
                        c.spec.locations.iter().cloned().zip(slugs).collect();
                    self.read_all(&pairs, team, now, &mut poll, &mut report, &mut reads)
                        .await;
                }
            }
            let mut status = evaluate(
                &c.spec,
                team,
                &views,
                &known,
                |l| reads.get(l).cloned(),
                c.status.as_ref(),
            );
            // RFC 0018 §4.2: copied with the team, from its namespace.
            if self.contact && status.team.is_some() {
                status.contact = contacts.get(c.namespace.as_str()).cloned().flatten();
            }
            // Only a confirmed project has facets and checks (RFC 0008 §4.2).
            if status.descriptor.is_some() {
                let hints = match c.spec.locations.first().and_then(|l| reads.get(l)) {
                    Some(LocationRead::Confirmed { hints, .. }) => hints.clone(),
                    _ => Hints::default(),
                };
                let extra = candidates(&c.spec.locations, &hints, &links, &views);
                if let Some(team) = team {
                    let pairs: Vec<(LocationRef, Slug)> = extra
                        .iter()
                        .filter_map(|l| Slug::parse(&l.slug).ok().map(|s| (l.clone(), s)))
                        .collect();
                    self.read_all(&pairs, team, now, &mut poll, &mut report, &mut reads)
                        .await;
                }
                attach(
                    &mut status,
                    &extra,
                    |l| reads.get(l).cloned(),
                    c.status.as_ref(),
                );
                declared.extend(
                    status
                        .locations
                        .iter()
                        .map(|l| (l.forge.clone(), l.slug.to_lowercase())),
                );
                // The platform's, or the team's own namespace; never a
                // workspace's (threats T12 and T13 of RFC 0007).
                let label_allowed = |ns: &str| match labels.get(ns) {
                    Some(l) if !l.contains_key(LABEL_WORKSPACE_NAMESPACE) => {
                        team_of(l).is_none_or(|t| Some(t) == team)
                    }
                    _ => false,
                };
                let empty = ComponentStatus::default();
                let old = c.status.as_ref().unwrap_or(&empty);
                let mut origins: BTreeMap<String, changes::Origin> = BTreeMap::new();
                let argocd = match deployments {
                    Some((apps, settings)) => {
                        let mut facets = argocd_facets(
                            &c.namespace,
                            &c.name,
                            &status,
                            apps,
                            settings,
                            label_allowed,
                        );
                        // RFC 0017 §4.2: on every Application, before the
                        // choice of the 32.
                        let check = argocd_check(&facets);
                        if self.deployments {
                            self.judge_deployments(
                                &mut facets,
                                apps,
                                &c.name,
                                &status,
                                &reads,
                                old,
                                now,
                                &mut poll,
                                &mut report,
                                &mut origins,
                            )
                            .await;
                        } else {
                            facets.iter_mut().for_each(without_deployment);
                        }
                        if let Some(counts) = report.deployments.as_mut() {
                            for s in facets.iter().filter_map(|f| f.state) {
                                let n = counts.entry(s).or_default();
                                *n = n.saturating_add(1);
                            }
                        }
                        status.facets = facets;
                        check
                    }
                    None => {
                        status.facets = old
                            .facets
                            .iter()
                            .filter(|f| f.source == Source::Argocd)
                            .cloned()
                            .collect();
                        old.checks.iter().find(|k| k.name == "argocd").cloned()
                    }
                };
                // RFC 0007 phase 4: each source on, listed or not (its
                // facets then keep their last state); a source off leaves.
                let mut tied: Vec<Facet> = Vec::new();
                for (source, listed) in objects {
                    match listed {
                        Some(list) => {
                            tied.extend(object_facets(&c.namespace, &c.name, list, label_allowed))
                        }
                        None => {
                            tied.extend(old.facets.iter().filter(|f| f.source == *source).cloned())
                        }
                    }
                }
                let objects_judged = objects_check(&tied);
                status.facets.extend(tied);
                // RFC 0017 §4.2: 32 kept by a total order, objects counted;
                // without this pass's Applications, the last count stays.
                let (kept, omitted) = select_facets(std::mem::take(&mut status.facets));
                status.facets = kept;
                status.facets_omitted = match deployments {
                    Some(_) => omitted.filter(|_| self.deployments),
                    None => old.facets_omitted.filter(|_| self.deployments),
                };
                let mirror = mirror_check(&mut status, &links);
                let code = self
                    .code_checks(c, &mut status, &reads, now, &mut poll, &mut report)
                    .await;
                let interfaces = self
                    .interface_checks(
                        c,
                        &mut status,
                        &reads,
                        routes.map(|r| (r, &label_allowed as &dyn Fn(&str) -> bool)),
                        now,
                        &mut poll,
                        &mut report,
                    )
                    .await;
                // Every check through the writer of its tab (RFC 0008
                // §5.1): the Build ones end in the CatalogBuild, never here.
                let mut writer = StatusWriter::default();
                writer
                    .for_tab(Tab::Code)
                    .extend(mirror.into_iter().chain(code));
                writer.for_tab(Tab::Interfaces).extend(interfaces);
                writer
                    .for_tab(Tab::Deployment)
                    .extend(argocd.into_iter().chain(objects_judged));
                // RFC 0020 §6.5: the plugins' checks, from what was read;
                // the first location's `protected` comes with its head.
                let mut panel_warnings = Vec::new();
                let facts = ComponentFacts {
                    namespace: &c.namespace,
                    name: &c.name,
                    status: &status,
                    protected: match c.spec.locations.first().and_then(|l| reads.get(l)) {
                        Some(LocationRead::Confirmed { protected, .. }) => Some(*protected),
                        _ => None,
                    },
                };
                for p in &self.plugins {
                    let r = report
                        .plugins
                        .entry(p.id.clone())
                        .or_insert_with(|| PluginReport {
                            up: true,
                            ..PluginReport::default()
                        });
                    let checks = p.checks(&facts, &old.checks, r);
                    writer.for_tab(Tab::Code).extend(checks);
                    // RFC 0020 §6.4: a confirmed project's tabs only.
                    let Some(team) = team else { continue };
                    let Some(answer) = p.panels(&facts, r) else {
                        kept_panels.push((c.namespace.clone(), format!("{}.{}.", c.name, p.id)));
                        continue;
                    };
                    for (tab, panel) in answer {
                        let name = format!("{}.{}.{tab}", c.name, p.id);
                        if name.len() > 253 {
                            continue;
                        }
                        let key = format!("{}.{tab}", p.id);
                        let access = tab_access(&c.spec, team, &known, &key);
                        panel_warnings.extend(wider_warning(&key, &access.wider));
                        if !access.teams.is_empty() {
                            panel_shares.entry(c.namespace.clone()).or_default().push((
                                c.name.clone(),
                                key,
                                name.clone(),
                                access.teams,
                            ));
                        }
                        panels.push(PanelWant {
                            namespace: c.namespace.clone(),
                            name,
                            target: TabTarget {
                                kind: catalog_api::TargetKind::Component,
                                namespace: c.namespace.clone(),
                                name: c.name.clone(),
                            },
                            plugin: p.id.clone(),
                            tab,
                            status: panel,
                            owner: (c.name.clone(), c.uid.clone()),
                        });
                    }
                }
                status.conditions.append(&mut panel_warnings);
                let build = match (team, self.build.is_some()) {
                    (Some(team), true) => {
                        let ctx = build::Ctx {
                            previous: &previous_builds,
                            now,
                        };
                        self.project_build(
                            c,
                            team,
                            &known,
                            &reads,
                            &ctx,
                            &mut poll,
                            &mut report,
                            &mut writer,
                        )
                        .await
                    }
                    _ => None,
                };
                let (checks, build_checks) = writer.into_parts();
                status.checks = checks;
                status.summary = CheckSummary::of(&status.checks);
                if let Some(b) = build {
                    status.conditions.extend(b.warning);
                    let mut want = b.want;
                    if b.fresh {
                        want.status.checks = build_checks;
                    }
                    if b.public && published(&c.spec, &status) {
                        builds.extend(build::public_copy(&want, self.build.as_ref()));
                    }
                    if status.ready().is_some_and(|r| r.status == "True") && !b.teams.is_empty() {
                        build_shares
                            .entry(c.namespace.clone())
                            .or_default()
                            .push((c.name.clone(), b.teams));
                    }
                    builds.push(want);
                }
                // RFC 0017 §4.2: built here, written by `sweep_operations`.
                // `None`: read nothing new this pass, the previous kept.
                let changed = match &self.operations {
                    Some(o) if o.changelog && self.deployments && team.is_some() => {
                        match deployments {
                            Some(_) => {
                                self.changes(&status.facets, &origins, now, &mut poll, &mut report)
                                    .await
                            }
                            None => None,
                        }
                    }
                    _ => Some(changes::Changes::default()),
                };
                if let (Some(team), Some(settings)) = (team, self.operations.as_ref()) {
                    let o = operations::project(c, &status, team, &known, settings);
                    status.conditions.extend(o.warning);
                    if let Some(mut want) = o.want {
                        match changed {
                            Some(ch) => {
                                want.status.changes = ch.all;
                                want.status.change_conditions = ch.conditions;
                                want.public_changes = ch.public;
                            }
                            None => {
                                if let Some(prev) = existing_operations
                                    .iter()
                                    .flatten()
                                    .find(|e| e.namespace == want.namespace && e.name == want.name)
                                    .and_then(|e| e.status.as_ref())
                                {
                                    want.status.changes.clone_from(&prev.changes);
                                    want.status
                                        .change_conditions
                                        .clone_from(&prev.change_conditions);
                                }
                            }
                        }
                        if o.public && published(&c.spec, &status) {
                            operations.extend(operations::public_copy(&want, settings));
                        }
                        if status.ready().is_some_and(|r| r.status == "True") && !o.teams.is_empty()
                        {
                            operations_shares
                                .entry(c.namespace.clone())
                                .or_default()
                                .push((c.name.clone(), o.teams));
                        }
                        operations.push(want);
                    }
                }
            }
            carry_times(&mut status, c.status.as_ref(), now);
            if c.status.as_ref() != Some(&status) {
                let first = status.descriptor.is_some()
                    && c.status.as_ref().is_none_or(|s| s.descriptor.is_none());
                match self.store.write_status(c, &status).await {
                    Ok(()) => {
                        if let Some(created) = c.created.filter(|_| first) {
                            report
                                .ready_delays
                                .push(now.duration_since(created).as_secs_f64());
                        }
                    }
                    Err(e) => report
                        .errors
                        .push(format!("status of {}/{}: {e}", c.namespace, c.name)),
                }
            }
            let copy = copy_name(&c.namespace, &c.name);
            match copy.clone().filter(|_| published(&c.spec, &status)) {
                // The finalizer comes before the copy: no copy without it.
                Some(name) => match if c.finalized {
                    Ok(())
                } else {
                    self.store.set_finalizer(c, true).await
                } {
                    Ok(()) => {
                        wanted.insert(
                            name,
                            (
                                format!("{}.{}", c.namespace, c.name),
                                c.spec.clone(),
                                status.clone(),
                            ),
                        );
                    }
                    Err(e) => report
                        .errors
                        .push(format!("finalizer of {}/{}: {e}", c.namespace, c.name)),
                },
                None if c.finalized => unpublish.push((c, copy)),
                None => {}
            }
            for k in &status.checks {
                let n = report.checks.entry((k.name.clone(), k.value)).or_default();
                *n = n.saturating_add(1);
            }
            if status.ready().is_some_and(|r| r.status == "True") {
                ready_count.0 = ready_count.0.saturating_add(1);
                ready
                    .entry(c.namespace.clone())
                    .or_default()
                    .push((c.name.clone(), c.spec.shared_with.clone()));
                uids.entry(c.namespace.clone())
                    .or_default()
                    .insert(c.name.clone(), c.uid.clone());
            } else {
                ready_count.1 = ready_count.1.saturating_add(1);
            }
        }
        report.ready = Some(ready_count);

        self.publish(&wanted, &unpublish, &mut report).await;
        if let (Some(_), Some((apps, _))) = (&self.build, deployments) {
            let ctx = build::Ctx {
                previous: &previous_builds,
                now,
            };
            self.brick_builds(apps, &namespaces, &ctx, &mut poll, &mut report, &mut builds)
                .await;
        }
        // A brick's Exploitation follows its Build: written only where its
        // Build may be (decision V1, the closed hypothesis of this lot).
        if let Some(settings) = &self.operations {
            operations.extend(operations::bricks(&builds, settings));
            // RFC 0019: the alerts join the same status, one writer.
            if let Some(alerts) = &self.alerts {
                let team_namespaces: BTreeSet<String> = namespaces
                    .iter()
                    .filter(|n| {
                        team_of(&n.labels).is_some()
                            && !n.labels.contains_key(LABEL_WORKSPACE_NAMESPACE)
                    })
                    .map(|n| n.name.clone())
                    .collect();
                let reads = std::mem::take(&mut self.alert_reads);
                report.alerts = alerts::attach(
                    &mut operations,
                    existing_operations.as_deref().unwrap_or_default(),
                    alerts,
                    &reads,
                    &team_namespaces,
                    deployments.map(|(apps, _)| apps),
                    &settings.public_namespace,
                    now,
                );
                report.beats.extend(
                    report
                        .alerts
                        .iter()
                        .filter(|a| a.up)
                        .map(|a| format!("{}{}", catalog_api::BEAT_ALERTS_PREFIX, a.id)),
                );
            }
        }
        // Without the Applications, the bricks' Builds were not computed:
        // theirs are not deleted on that partial picture (the last state stays).
        let complete = self.build.is_none() || deployments.is_some();
        self.sweep_builds(&builds, existing_builds.as_deref(), complete, &mut report)
            .await;
        self.sweep_operations(
            &operations,
            existing_operations.as_deref(),
            complete,
            &mut report,
        )
        .await;
        self.sweep_panels(
            &panels,
            &kept_panels,
            existing_panels.as_deref(),
            &mut report,
        )
        .await;

        // Rights change only on a complete picture: a failed listing of the
        // users or the teams must not empty them.
        match (&users, &teams) {
            (Ok(users), Ok(_)) => {
                let mut bindings: u64 = 0;
                for ns in &namespaces {
                    let Some(team) = team_of(&ns.labels) else {
                        continue;
                    };
                    let mut g = grants(
                        team,
                        ready.get(&ns.name).map_or(&[][..], Vec::as_slice),
                        users,
                        &known,
                    );
                    // Build rights only while the feature is on (§6.P.15).
                    if self.build.is_some() {
                        (g.build_readers, g.build_shares) = build_grants(
                            team,
                            build_shares.get(&ns.name).map_or(&[][..], Vec::as_slice),
                            users,
                        );
                    }
                    // Exploitation rights only while the feature is on.
                    if self.operations.is_some() {
                        (g.operations_readers, g.operations_shares) = build_grants(
                            team,
                            operations_shares
                                .get(&ns.name)
                                .map_or(&[][..], Vec::as_slice),
                            users,
                        );
                    }
                    // RFC 0020 §6.4: plugin tab rights while one has a tab.
                    if self.plugins.iter().any(|p| !p.tabs.is_empty()) {
                        g.panel_readers = build_grants(team, &[], users).0;
                        g.panel_shares = panel_shares
                            .get(&ns.name)
                            .into_iter()
                            .flatten()
                            .flat_map(|(component, key, panel, teams)| {
                                build_grants(team, &[(component.clone(), teams.clone())], users)
                                    .1
                                    .into_iter()
                                    .map(|s| PanelShare {
                                        component: component.clone(),
                                        key: key.clone(),
                                        panel: panel.clone(),
                                        subjects: s.subjects,
                                    })
                            })
                            .collect();
                    }
                    let owners = uids.remove(&ns.name).unwrap_or_default();
                    bindings =
                        bindings.saturating_add(u64::try_from(g.bindings()).unwrap_or(u64::MAX));
                    if let Err(e) = self.store.apply_grants(&ns.name, &g, &owners).await {
                        report.errors.push(format!("grants of {}: {e}", ns.name));
                    }
                }
                report.grants = Some(bindings);
            }
            (Err(e), _) => report
                .errors
                .push(format!("users: {e}; rights left unchanged")),
            (_, Err(_)) => report.errors.push("rights left unchanged (teams)".into()),
        }

        if let (Some(m), Some(listed)) = (&self.mirrors, mirrors) {
            match listed {
                Ok(mirrors) => {
                    let wanted = discovered(&m.forge, &mirrors, &declared);
                    let mut ok = true;
                    let existing = self.store.discovered().await;
                    for (name, spec) in &wanted {
                        // An unchanged mirror is not written again.
                        let same = existing
                            .as_ref()
                            .is_ok_and(|all| all.iter().any(|(n, s)| n == name && s == spec));
                        if !same && let Err(e) = self.store.apply_discovered(name, spec).await {
                            ok = false;
                            report.errors.push(format!("discovered {name}: {e}"));
                        }
                    }
                    match existing {
                        Ok(existing) => {
                            for (name, _) in existing {
                                if !wanted.iter().any(|(n, _)| *n == name)
                                    && let Err(e) = self.store.delete_discovered(&name).await
                                {
                                    report.errors.push(format!("deleting {name}: {e}"));
                                }
                            }
                        }
                        Err(e) => {
                            ok = false;
                            report.errors.push(format!("discovered: {e}"));
                        }
                    }
                    if ok {
                        report.beats.push(SOURCE_FORGEJO_CR.to_owned());
                    }
                }
                Err(e) => report
                    .errors
                    .push(format!("source {SOURCE_FORGEJO_CR}: {e}")),
            }
        }

        for (i, f) in self.forges.iter_mut().enumerate() {
            let set = poll.used.get(i).cloned().unwrap_or_default();
            f.cache.retain(|k, _| set.contains(k));
            let set = poll.files_used.get(i).cloned().unwrap_or_default();
            f.files.retain(|k, _| set.contains(k));
            f.trees.retain(|k, _| set.contains(k));
            let set = poll.statuses_used.get(i).cloned().unwrap_or_default();
            f.statuses.retain(|k, _| set.contains(k));
            let set = poll.heads_used.get(i).cloned().unwrap_or_default();
            f.heads.retain(|k, _| set.contains(k));
            let set = poll.defs_used.get(i).cloned().unwrap_or_default();
            f.definitions.retain(|k, _| set.contains(k));
            // RFC 0017: no Applications read this pass, nothing judged; keep
            // the deployment caches rather than read them all again after.
            if deployments.is_some() {
                let set = poll.refs_used.get(i).cloned().unwrap_or_default();
                f.refs.retain(|k, _| set.contains(k));
                let set = poll.tags_used.get(i).cloned().unwrap_or_default();
                f.tags.retain(|k, _| set.contains(k));
                let set = poll.changelogs_used.get(i).cloned().unwrap_or_default();
                f.changelogs.retain(|k, _| set.contains(k));
                let set = poll.releases_used.get(i).cloned().unwrap_or_default();
                f.releases.retain(|k, _| set.contains(k));
            }
            let had_failure = poll.failed.get(i).copied().unwrap_or(false);
            if poll.due.get(i).copied().unwrap_or(false) {
                f.last_poll = Some(now);
                f.healthy = !had_failure;
            } else if had_failure {
                f.healthy = false;
            }
            if f.healthy && f.blocked_until.is_none_or(|t| t <= now) {
                report.beats.push(f.view.id.clone());
            }
        }
        report.eol = self.technologies.as_ref().and_then(Technologies::health);
        report
    }

    /// The copies of `catalog-public` become exactly `wanted` (written only
    /// when they changed); every other copy is swept, whatever left it
    /// behind (RFC 0007 §6.2). A declaration no longer published loses its
    /// finalizer once its copy is gone.
    async fn publish(
        &self,
        wanted: &Wanted,
        unpublish: &[(&ComponentView, Option<String>)],
        report: &mut ComponentReport,
    ) {
        let existing = match self.store.published().await {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(format!("public copies: {e}"));
                return;
            }
        };
        let by_name: BTreeMap<&str, &ComponentView> =
            existing.iter().map(|e| (e.name.as_str(), e)).collect();
        for (name, (source, spec, status)) in wanted {
            let same = by_name
                .get(name.as_str())
                .is_some_and(|e| e.spec == *spec && e.status.as_ref() == Some(status));
            if !same && let Err(e) = self.store.apply_published(name, source, spec, status).await {
                report.errors.push(format!("public copy {name}: {e}"));
            }
        }
        let mut gone_failed = BTreeSet::new();
        for e in existing.iter().filter(|e| !wanted.contains_key(&e.name)) {
            if let Err(err) = self.store.delete_published(&e.name).await {
                report.errors.push(format!("sweeping {}: {err}", e.name));
                gone_failed.insert(e.name.clone());
            }
        }
        for (c, copy) in unpublish {
            if copy.as_ref().is_some_and(|n| gone_failed.contains(n)) {
                continue;
            }
            if let Err(e) = self.store.set_finalizer(c, false).await {
                report
                    .errors
                    .push(format!("finalizer of {}/{}: {e}", c.namespace, c.name));
            }
        }
    }

    /// The technologies of a confirmed project and the Code checks drawn
    /// from them (RFC 0008 §4.2, phase 2), read on its first location at
    /// its head commit. Without an answer (forge unreachable, quota), the
    /// last technologies, checks and warning are kept.
    async fn code_checks(
        &mut self,
        c: &ComponentView,
        status: &mut ComponentStatus,
        reads: &BTreeMap<LocationRef, LocationRead>,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Vec<Check> {
        let Some(tech) = self.technologies.as_mut() else {
            return Vec::new();
        };
        let first = c.spec.locations.first();
        let found = match first.and_then(|l| reads.get(l).map(|r| (l, r))) {
            Some((
                l,
                LocationRead::Confirmed {
                    head: Some(head),
                    hints,
                    ..
                },
            )) => match (
                self.forges.iter().position(|f| f.view.id == l.forge),
                Slug::parse(&l.slug),
            ) {
                (Some(i), Ok(slug)) => Some((i, slug, head.clone(), hints.eol.clone())),
                _ => None,
            },
            _ => None,
        };
        let files = match found {
            Some((i, slug, head, eol)) => {
                let key = (slug.to_string(), head.clone());
                if let Some(set) = poll.files_used.get_mut(i) {
                    set.insert(key.clone());
                }
                match self.forges.get_mut(i) {
                    Some(entry) => match entry.files.get(&key) {
                        Some(f) => Some((f.clone(), eol)),
                        None => {
                            let read = read_files(entry, &slug, &head, now, report).await;
                            if read.is_none()
                                && let Some(f) = poll.failed.get_mut(i)
                            {
                                *f = true;
                            }
                            read.map(|f| {
                                entry.files.insert(key, f.clone());
                                (f, eol)
                            })
                        }
                    },
                    None => None,
                }
            }
            None => None,
        };
        let old = c.status.clone().unwrap_or_default();
        let Some((files, eol)) = files else {
            status.technologies = old.technologies;
            status
                .conditions
                .extend(old.conditions.into_iter().filter(|k| {
                    [
                        reason::FILE_UNREADABLE,
                        reason::TREE_TRUNCATED,
                        reason::TECH_FILES_TRUNCATED,
                    ]
                    .contains(&k.type_.as_str())
                }));
            return old
                .checks
                .into_iter()
                .filter(|k| k.name == RUNTIME_EOL || k.name == RUNTIME_PINNED)
                .collect();
        };
        let mut techs = collect(&files, &eol);
        let products: BTreeSet<String> = techs.iter().filter_map(|t| t.product.clone()).collect();
        for p in &products {
            if let Some(e) = tech.refresh(p, now).await {
                report.errors.push(e);
            }
        }
        let today = now.to_zoned(TimeZone::UTC).date();
        let eol_check = runtime_eol(
            &mut techs,
            |p| tech.releases(p, now),
            today,
            tech.settings.grace_days,
        );
        let pinned = runtime_pinned(&techs);
        status.technologies = techs;
        let warn = |type_: &str, message: String| Condition {
            type_: type_.to_owned(),
            status: "True".to_owned(),
            reason: type_.to_owned(),
            message: message.chars().take(1024).collect(),
            last_transition_time: None,
        };
        if !files.unreadable.is_empty() {
            status.conditions.push(warn(
                reason::FILE_UNREADABLE,
                format!("ignored: {}", files.unreadable.join("; ")),
            ));
        }
        if files.tree_truncated {
            status.conditions.push(warn(
                reason::TREE_TRUNCATED,
                "tree too large to list: root files only".to_owned(),
            ));
        }
        if let Some(n) = files.candidates {
            status.conditions.push(warn(
                reason::TECH_FILES_TRUNCATED,
                format!(
                    "{n} candidate files, {} read (closest to the root)",
                    tree::MAX_TECH_FILES
                ),
            ));
        }
        eol_check.into_iter().chain(pinned).collect()
    }

    /// RFC 0017 §4.2, path 1: each facet whose Application reads the
    /// project's repository gets the ref it follows, its state from
    /// `sync.status` and `sync.revision`, and, when behind, the compare
    /// link. The default branch's head is the one the location read gave;
    /// another branch is read at the forge's poll, 4 at most per project.
    /// A forge that did not answer this pass: `Unknown`, the previous
    /// facet's ref kept. Then path 2 ([`Self::judge_artefacts`]).
    #[expect(
        clippy::too_many_arguments,
        reason = "the pass's own state, as `project_build` takes it"
    )]
    async fn judge_deployments(
        &mut self,
        facets: &mut [Facet],
        apps: &[ApplicationView],
        name: &str,
        status: &ComponentStatus,
        reads: &BTreeMap<LocationRef, LocationRead>,
        old: &ComponentStatus,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
        origins: &mut BTreeMap<String, changes::Origin>,
    ) {
        let repos = project_repos(status);
        let mut tracked: BTreeSet<(usize, String, String)> = BTreeSet::new();
        for f in facets.iter_mut().filter(|f| f.via.is_some()) {
            let Some(app) = apps.iter().find(|a| a.name == f.name) else {
                continue;
            };
            let Some(source) = project_source(app, &repos) else {
                continue;
            };
            let previous = old
                .facets
                .iter()
                .find(|p| p.source == Source::Argocd && p.name == f.name);
            let key = repo_key(&source.repo_url);
            let found = status
                .locations
                .iter()
                .filter(|l| l.confirmed && l.url.as_deref().and_then(repo_key) == key)
                .find_map(|l| {
                    let i = self.forges.iter().position(|e| e.view.id == l.forge)?;
                    let slug = Slug::parse(&l.slug).ok()?;
                    let read = reads.get(&LocationRef {
                        forge: l.forge.clone(),
                        slug: l.slug.clone(),
                    });
                    Some((i, slug, read))
                });
            let Some((i, slug, read)) = found else {
                unknown(f, previous);
                continue;
            };
            let Some(LocationRead::Confirmed {
                meta,
                head: Some(default_head),
                ..
            }) = read
            else {
                unknown(f, previous);
                continue;
            };
            let default_branch = meta.default_branch.clone();
            let public = !meta.private;
            // (branch compared with, its head, the ref said, pinned)
            let (against, head, said, pinned) = match track(&source.target_revision) {
                None => {
                    not_comparable(f, DeployStateReason::RefInvalid);
                    continue;
                }
                Some(Track::Default) => (
                    default_branch.clone(),
                    Some(default_head.clone()),
                    default_branch,
                    false,
                ),
                Some(Track::Commit(c)) => (default_branch, Some(default_head.clone()), c, true),
                Some(Track::Branch(b)) if b == default_branch => {
                    (b.clone(), Some(default_head.clone()), b, false)
                }
                Some(Track::Branch(b)) => {
                    let k = (i, slug.to_string(), b.clone());
                    if !tracked.contains(&k) && tracked.len() >= MAX_TRACKED_REFS {
                        not_comparable(f, DeployStateReason::TooManyRefs);
                        continue;
                    }
                    tracked.insert(k);
                    match self.ref_head(i, &slug, &b, now, poll, report).await {
                        RefHead::Commit(h) => (b.clone(), Some(h), b, false),
                        RefHead::Missing => (default_branch, Some(default_head.clone()), b, true),
                        RefHead::NotRead => (b.clone(), None, b, false),
                    }
                }
            };
            let Some(head) = head else {
                unknown(f, previous);
                continue;
            };
            f.tracked_ref = Some(said);
            f.pinned = pinned;
            let s = state(app.sync.as_deref(), source.synced.as_deref(), &head);
            f.state = Some(s);
            // Built always: the changelog keeps it when nothing is pending.
            let link = match (&f.revision, self.forges.get(i)) {
                (Some(rev), Some(entry)) => entry.web.as_ref().and_then(|(kind, web)| {
                    compare_url(*kind, web, &entry.view.host, &slug, rev, &against)
                }),
                _ => None,
            };
            if s == DeployState::Behind {
                f.compare_url.clone_from(&link);
            }
            origins.insert(
                f.name.clone(),
                changes::Origin {
                    i,
                    slug,
                    head: Some(head),
                    public,
                    compare_url: link,
                },
            );
        }
        self.judge_artefacts(
            facets, apps, name, status, reads, old, now, poll, report, origins,
        )
        .await;
    }

    /// RFC 0017 §4.2, path 2: a facet without a source of the project
    /// gets the tag of its image or chart named after the project, found
    /// in the first page of tags of the project's first confirmed location
    /// (read at the forge's poll, only when such an artefact exists), and
    /// is behind a higher stable tag. The compare link goes from that tag
    /// to the default branch.
    #[expect(
        clippy::too_many_arguments,
        reason = "the pass's own state, as `judge_deployments` takes it"
    )]
    async fn judge_artefacts(
        &mut self,
        facets: &mut [Facet],
        apps: &[ApplicationView],
        name: &str,
        status: &ComponentStatus,
        reads: &BTreeMap<LocationRef, LocationRead>,
        old: &ComponentStatus,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
        origins: &mut BTreeMap<String, changes::Origin>,
    ) {
        // Decision 9: the repositories', the project's, the descriptors' names.
        let confirmed: Vec<(&catalog_api::LocationStatus, Option<&LocationRead>)> = status
            .locations
            .iter()
            .filter(|l| l.confirmed)
            .map(|l| {
                let read = reads.get(&LocationRef {
                    forge: l.forge.clone(),
                    slug: l.slug.clone(),
                });
                (l, read)
            })
            .collect();
        let mut names: Vec<String> = vec![name.to_owned()];
        for (l, read) in &confirmed {
            names.extend(Slug::parse(&l.slug).ok().map(|s| s.repo().to_owned()));
            if let Some(LocationRead::Confirmed { descriptor, .. }) = read {
                names.extend(descriptor.name.clone());
            }
        }
        for f in facets
            .iter_mut()
            .filter(|f| f.state_reason == Some(DeployStateReason::NoProjectSource))
        {
            let Some(app) = apps.iter().find(|a| a.name == f.name) else {
                continue;
            };
            let found = match artefacts(app, &names) {
                Ok(found) => found,
                Err(why) => {
                    not_comparable(f, why);
                    continue;
                }
            };
            let previous = old
                .facets
                .iter()
                .find(|p| p.source == Source::Argocd && p.name == f.name);
            let location = confirmed.iter().find_map(|(l, read)| {
                let i = self.forges.iter().position(|e| e.view.id == l.forge)?;
                let slug = Slug::parse(&l.slug).ok()?;
                match read {
                    Some(LocationRead::Confirmed { meta, head, .. }) => Some((
                        i,
                        slug,
                        meta.default_branch.clone(),
                        head.clone(),
                        !meta.private,
                    )),
                    _ => None,
                }
            });
            let Some((i, slug, default_branch, head, public)) = location else {
                unknown(f, previous);
                continue;
            };
            let page = match self.tag_page(i, &slug, now, poll, report).await {
                TagsRead::Page(page) => page,
                TagsRead::Forbidden => {
                    not_comparable(f, DeployStateReason::TagsForbidden);
                    continue;
                }
                TagsRead::NotRead => {
                    unknown(f, previous);
                    continue;
                }
            };
            let b = match by_tag(&found, &page) {
                Ok(b) => b,
                Err(why) => {
                    if page.full {
                        // Decision 10: deployed beyond the first page.
                        tracing::warn!(
                            application = %f.name,
                            repository = %slug,
                            "deployed tag not in the first page of tags (full or too large)"
                        );
                    }
                    not_comparable(f, why);
                    continue;
                }
            };
            f.state = Some(b.state);
            f.state_reason = None;
            f.via = Some(b.via);
            f.tracked_ref = Some(default_branch.clone());
            let link = match (&b.deployed.tag, self.forges.get(i)) {
                (Some(tag), Some(entry)) => entry.web.as_ref().and_then(|(kind, web)| {
                    compare_url(*kind, web, &entry.view.host, &slug, tag, &default_branch)
                }),
                _ => None,
            };
            if b.state == DeployState::Behind {
                f.compare_url.clone_from(&link);
            }
            origins.insert(
                f.name.clone(),
                changes::Origin {
                    i,
                    slug: slug.clone(),
                    head,
                    public,
                    compare_url: link,
                },
            );
            f.deployed = Some(b.deployed);
            f.newer_tags = b.newer_tags;
            f.mixed = b.mixed;
        }
    }

    /// The first page of tags of `slug` on forge `i`: once per poll, from
    /// the cache between two (RFC 0017 §6.2, T6). A `403` is said, not a
    /// failure of the forge.
    async fn tag_page(
        &mut self,
        i: usize,
        slug: &Slug,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> TagsRead {
        let key = slug.to_string();
        let first_use = poll
            .tags_used
            .get_mut(i)
            .is_some_and(|set| set.insert(key.clone()));
        let fresh = first_use && poll.due.get(i).copied().unwrap_or(true);
        let Some(entry) = self.forges.get_mut(i) else {
            return TagsRead::NotRead;
        };
        let cached = entry.tags.get(&key).cloned();
        if let Some(t) = cached.clone().filter(|_| !fresh) {
            return t;
        }
        if entry.blocked_until.is_some_and(|t| t > now) {
            return cached.unwrap_or(TagsRead::NotRead);
        }
        report.forge_calls = report.forge_calls.saturating_add(1);
        let read = match entry.client.tags(slug).await {
            Ok(page) => TagsRead::Page(page),
            Err(ForgeFailure::Forbidden) => TagsRead::Forbidden,
            Err(f) => {
                let label = format!("{}:{slug}", entry.view.id);
                if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report.errors.push(format!("tags of {label}: {m}"));
                }
                if let Some(x) = poll.failed.get_mut(i) {
                    *x = true;
                }
                return TagsRead::NotRead;
            }
        };
        entry.tags.insert(key, read.clone());
        read
    }

    /// The head of `branch` on forge `i`: once per poll, from the cache
    /// between two (RFC 0017 §4.2). A `404` is a tag, not a failure.
    async fn ref_head(
        &mut self,
        i: usize,
        slug: &Slug,
        branch: &str,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> RefHead {
        let key = (slug.to_string(), branch.to_owned());
        let first_use = poll
            .refs_used
            .get_mut(i)
            .is_some_and(|set| set.insert(key.clone()));
        let fresh = first_use && poll.due.get(i).copied().unwrap_or(true);
        let Some(entry) = self.forges.get_mut(i) else {
            return RefHead::NotRead;
        };
        let cached = entry.refs.get(&key).cloned();
        if let Some(h) = cached.clone().filter(|_| !fresh) {
            return h;
        }
        if entry.blocked_until.is_some_and(|t| t > now) {
            return cached.unwrap_or(RefHead::NotRead);
        }
        report.forge_calls = report.forge_calls.saturating_add(1);
        let read = match entry.client.head(slug, branch).await {
            Ok(h) => RefHead::Commit(h.commit),
            Err(ForgeFailure::Unreachable(m)) if m == "HTTP 404" => RefHead::Missing,
            Err(f) => {
                let label = format!("{}:{slug}", entry.view.id);
                if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report.errors.push(format!("head {branch} of {label}: {m}"));
                }
                if let Some(x) = poll.failed.get_mut(i) {
                    *x = true;
                }
                return RefHead::NotRead;
            }
        };
        entry.refs.insert(key, read.clone());
        read
    }

    /// Reads `locations` for `team`, once per poll and forge, from the
    /// cache between two polls; the answers land in `reads`.
    async fn read_all(
        &mut self,
        locations: &[(LocationRef, Slug)],
        team: &str,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
        reads: &mut BTreeMap<LocationRef, LocationRead>,
    ) {
        for (loc, slug) in locations {
            let Some(i) = self.forges.iter().position(|f| f.view.id == loc.forge) else {
                continue;
            };
            let key = (slug.to_string(), team.to_owned());
            // Read once per poll: a second declaration of the same
            // repository in this pass reuses the answer.
            let first_use = poll
                .used
                .get_mut(i)
                .is_some_and(|set| set.insert(key.clone()));
            let fresh = first_use && poll.due.get(i).copied().unwrap_or(true);
            let Some(entry) = self.forges.get_mut(i) else {
                continue;
            };
            let read = match entry.cache.get(&key) {
                Some(r) if !fresh => Some(r.clone()),
                _ => read_location(entry, slug, team, now, report).await,
            };
            if let Some(r) = read {
                if matches!(r, LocationRead::Unreachable(_))
                    && let Some(f) = poll.failed.get_mut(i)
                {
                    *f = true;
                }
                entry.cache.insert(key, r.clone());
                reads.insert(loc.clone(), r);
            }
        }
    }
}

/// The technology files of `slug` at `head` (RFC 0014 §5.2): its tree,
/// then the files [`tree::filter`] keeps (the six root names when the tree
/// is too large). `None` on a failure or while a quota waits: the last
/// state is kept, nothing cached, the next pass asks again. A file the
/// forge refuses (a `4xx`) is unreadable, the others kept. The selection
/// is kept per `(slug, commit)`: a read stopped after the tree resumes
/// from the files.
async fn read_files<F: Forge>(
    entry: &mut ForgeEntry<F>,
    slug: &Slug,
    head: &str,
    now: Timestamp,
    report: &mut ComponentReport,
) -> Option<Files> {
    if entry.blocked_until.is_some_and(|t| t > now) {
        return None;
    }
    let label = format!("{}:{slug}", entry.view.id);
    let key = (slug.to_string(), head.to_owned());
    let (selection, too_large) = match entry.trees.get(&key) {
        Some(kept) => kept.clone(),
        None => {
            report.forge_calls = report.forge_calls.saturating_add(1);
            let answer = match entry.client.tree(slug, head).await {
                Ok(a) => a,
                Err(f) => {
                    if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                        report.errors.push(format!("tree of {label}: {m}"));
                    }
                    return None;
                }
            };
            report.forge_calls = report.forge_calls.saturating_add(
                usize::try_from(answer.pages.saturating_sub(1)).unwrap_or(usize::MAX),
            );
            let chosen = match answer.read {
                TreeRead::TooLarge => (tree::root(), true),
                TreeRead::Listed(entries) => (tree::filter(&entries), false),
            };
            entry.trees.insert(key, chosen.clone());
            chosen
        }
    };
    let mut files = Files {
        tree_truncated: too_large,
        ..Files::default()
    };
    if selection.candidates > selection.files.len() {
        files.candidates = Some(selection.candidates);
    }
    for (path, file) in &selection.files {
        report.forge_calls = report.forge_calls.saturating_add(1);
        match entry.client.tech_file(slug, head, path).await {
            Ok(FileRead::Absent) => {}
            Ok(FileRead::Found(bytes)) => files.add(path.as_str(), *file, Some(&bytes)),
            Ok(FileRead::TooLarge) => files.too_large(path.as_str()),
            Err(ForgeFailure::Forbidden) => files
                .unreadable
                .push(format!("{}: HTTP 403", path.as_str())),
            Err(ForgeFailure::Unreachable(m)) if m.starts_with("HTTP 4") => {
                files.unreadable.push(format!("{}: {m}", path.as_str()))
            }
            Err(f) => {
                if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report
                        .errors
                        .push(format!("{} of {label}: {m}", path.as_str()));
                }
                return None;
            }
        }
    }
    Some(files)
}

fn failure(entry: &mut ForgeEntry<impl Forge>, now: Timestamp, f: ForgeFailure) -> LocationRead {
    match f {
        ForgeFailure::Unreachable(m) => LocationRead::Unreachable(m),
        ForgeFailure::Down(m) => {
            // Its other repositories would each wait the timeout: none is
            // asked before the next poll (the last state is kept).
            entry.blocked_until = now.checked_add(entry.poll).ok();
            LocationRead::Unreachable(m)
        }
        ForgeFailure::Forbidden => LocationRead::Unreachable("HTTP 403".into()),
        ForgeFailure::Quota { retry_after_secs } => {
            let until = now
                .checked_add(quota_wait(entry.poll, retry_after_secs))
                .ok();
            entry.blocked_until = until;
            LocationRead::Unreachable("quota exhausted, waiting".into())
        }
    }
}

/// The answers of RFC 0007 §4.3: repository (its `404` is the forge's or
/// the access's), then the descriptor (its `404` is "not confirmed"), then
/// the head commit, **only once confirmed**. `None` while a quota waits.
async fn read_location<F: Forge>(
    entry: &mut ForgeEntry<F>,
    slug: &Slug,
    team: &str,
    now: Timestamp,
    report: &mut ComponentReport,
) -> Option<LocationRead> {
    if entry.blocked_until.is_some_and(|t| t > now) {
        return entry
            .cache
            .get(&(slug.to_string(), team.to_owned()))
            .cloned();
    }
    let label = format!("{}:{slug}", entry.view.id);
    report.forge_calls = report.forge_calls.saturating_add(1);
    let meta = match entry.client.repo(slug).await {
        Ok(m) => m,
        Err(f) => return Some(failure(entry, now, f)),
    };
    report.forge_calls = report.forge_calls.saturating_add(1);
    let file = match entry.client.descriptor(slug, &meta.default_branch).await {
        Ok(FileRead::Absent) => None,
        Ok(FileRead::Found(bytes)) => Some(bytes),
        Ok(FileRead::TooLarge) => {
            return Some(LocationRead::Invalid(format!(
                "catalog-info.yaml of {label}: larger than {} bytes",
                catalog_domain::descriptor::MAX_BYTES
            )));
        }
        Err(f) => return Some(failure(entry, now, f)),
    };
    Some(match confirm(file.as_deref(), team, &label) {
        Confirmation::NotConfirmed(m) => LocationRead::NotConfirmed(m),
        Confirmation::Invalid(m) => LocationRead::Invalid(m),
        Confirmation::Confirmed(descriptor, hints) => {
            report.forge_calls = report.forge_calls.saturating_add(1);
            let (head, protected) = match entry.client.head(slug, &meta.default_branch).await {
                Ok(h) => (Some(h.commit), h.protected),
                Err(f) => return Some(failure(entry, now, f)),
            };
            LocationRead::Confirmed {
                descriptor,
                meta,
                head,
                protected,
                hints,
            }
        }
    })
}

#[cfg(test)]
mod tests;
