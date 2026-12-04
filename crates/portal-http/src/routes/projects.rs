//! `/api/v1/components`: the projects the viewer may read (RFC 0007 §4.4,
//! §5.4), every read relayed with the viewer's token. Kubernetes cannot
//! answer "everything I may see", so the portal asks, as the viewer:
//! 1. the projects of `catalog-public`;
//! 2. each team namespace of the index: `list`, allowed for one's team;
//! 3. where refused: a `SelfSubjectRulesReview` to find what was shared
//!    by name, then a `get` of each — the `get` is what the apiserver
//!    decides on; the review only discovers (it may miss, never show).

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{Path, State};
use catalog_api::{
    CatalogBuild, CatalogOperations, Check, CheckValue, Component, DeployState, DeployStateReason,
    DeployVia, LABEL_ORIGIN, LABEL_SOURCE, ORIGIN_PUBLISHED, RelationKind, RelationType, SpecState,
    StatusState, Support, TargetKind, Visibility, reason, safe_link, tab_object_name,
};

use jiff::Timestamp;
use kube::ResourceExt;
use portal_auth::Viewer;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::relay::KubeClient;
use crate::routes::api::{Freshness, freshness_of, read_index};
use crate::routes::teams::build_of;

/// The check drawn from endoflife.date's data (RFC 0008 §4.2).
pub(crate) const RUNTIME_EOL: &str = "runtime-eol";
/// Most objects shared by name read per namespace.
const MAX_SHARED: usize = 100;
/// Most apiserver reads one page costs (lists, reviews, gets): past it the
/// page says it is truncated rather than growing with the number of teams.
// shortcut: one page of 100 per namespace and no `continue` on this route;
// paginate when a team declares more than 100 projects (RFC 0007 O5).
const MAX_READS: usize = 200;

/// A project in the list. `ready: false` carries its reason, and nothing
/// read from its repository.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub namespace: String,
    pub name: String,
    /// The owning team (the namespace's).
    pub team: Option<String>,
    pub title: Option<String>,
    /// `Ready` of the object; absent while the operator has not written it.
    pub ready: Option<bool>,
    /// The `Ready` reason (`OwnerNotConfirmed`, ...).
    pub reason: Option<String>,
    /// The forges of its confirmed locations.
    pub forges: Vec<String>,
    /// Read through a share by name, not as a member of the team.
    pub shared: bool,
    /// RFC 0013 §4.4, from the same object, once it is `Ready`: what a
    /// row needs to say whether the project asks for something.
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub lifecycle: Option<String>,
    /// RFC 0015 §4.4: `spec.system` of its descriptor, which the graph's
    /// overview groups by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The head commit of the first confirmed location.
    pub head: Option<String>,
    /// Code, Interfaces and Déploiement; never Build's (RFC 0008 T1). Name
    /// and value only: a row shows a mark, the card says why (RFC 0013 §18).
    pub checks: Vec<CheckMark>,
    /// The Build object's counts; `null`: none, or not readable by the
    /// viewer (another team's project).
    pub build: Option<BuildCounts>,
    /// RFC 0014 §4.4: `metadata.name` of its descriptor, which a reference
    /// may name it by (decision 8).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub descriptor_name: Option<String>,
    /// The references its descriptor declares, as written: the browser
    /// resolves them against what it lists (threat T1). 32 at most.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<ProjectRelation>,
    /// The names of its `kind: API` documents (16 at most).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub apis: Vec<String>,
    /// RFC 0014 phase 2: the bricks it is known in (32 at most), a link
    /// the cluster knows without any declaration.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub facets: Vec<ProjectFacet>,
    /// RFC 0017 §4.2: `host/owner/repo` of its confirmed locations (8 at
    /// most): the browser resolves a brick's `deployedFrom` against them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repo_keys: Vec<String>,
    /// RFC 0017 §4.4: its Applications' versions and states (32 at most).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deploy: Vec<DeploySummary>,
    /// What the 32 left out: a brick absent from `deploy` is « à jour »
    /// only when every one left out is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facets_omitted: Option<FacetsOmittedView>,
}

/// One Application of a project, in the list (RFC 0017 §4.4).
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeploySummary {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<DeployStateView>,
    /// The deployed commit, 7 characters (shown, never compared), or the
    /// tag on path 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployed_at: Option<String>,
}

/// `upToDate`, `behind`, `notComparable` or `unknown` (RFC 0017 §4.2).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeployStateView {
    UpToDate,
    Behind,
    NotComparable,
    Unknown,
}

impl From<DeployState> for DeployStateView {
    fn from(s: DeployState) -> Self {
        match s {
            DeployState::UpToDate => Self::UpToDate,
            DeployState::Behind => Self::Behind,
            DeployState::NotComparable => Self::NotComparable,
            DeployState::Unknown => Self::Unknown,
        }
    }
}

/// Why an Application is not comparable (RFC 0017 §4.2).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeployReasonView {
    NoProjectSource,
    TooManyRefs,
    RefInvalid,
    TagNotFound,
    NotSemver,
    TagsForbidden,
}

/// Where the version comes from: a commit (path 1), an image's or the
/// chart's tag (path 2).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeployViaView {
    Commit,
    Image,
    Chart,
}

/// The facets left out of the 32 (RFC 0017 §4.2).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FacetsOmittedView {
    pub total: u32,
    /// Among them, Applications `Synced`/`Healthy` and up to date.
    pub up_to_date: u32,
}

/// A project's place in a brick: its source (`argocd`, `angos`, ...) and
/// the object's name there.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFacet {
    pub source: String,
    pub name: String,
}

/// One reference of a descriptor (RFC 0014 §4.4).
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRelation {
    #[serde(rename = "type")]
    pub type_: RelationTypeView,
    pub kind: RelationKindView,
    /// Absent: the declaring project's team.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    pub name: String,
}

#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RelationTypeView {
    DependsOn,
    ConsumesApi,
    ProvidesApi,
}

#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RelationKindView {
    Component,
    Resource,
    Api,
}

impl ProjectRelation {
    /// `None` for a value this portal does not know (a newer operator's).
    pub(crate) fn of(r: &catalog_api::Relation) -> Option<Self> {
        Some(Self {
            type_: match r.type_ {
                RelationType::DependsOn => RelationTypeView::DependsOn,
                RelationType::ConsumesApi => RelationTypeView::ConsumesApi,
                RelationType::ProvidesApi => RelationTypeView::ProvidesApi,
                RelationType::Unknown => return None,
            },
            kind: match r.kind {
                RelationKind::Component => RelationKindView::Component,
                RelationKind::Resource => RelationKindView::Resource,
                RelationKind::Api => RelationKindView::Api,
                RelationKind::Unknown => return None,
            },
            team: r.team.clone(),
            name: r.name.clone(),
        })
    }
}

/// The statuses of a project's default branch, counted (RFC 0013 §4.4).
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BuildCounts {
    pub statuses: u32,
    pub failed: u32,
    pub pending: u32,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPage {
    pub items: Vec<ProjectSummary>,
    /// Not everything could be read: a namespace held more than one page
    /// (100), or more than 100 shares, or the page reached its read budget.
    pub truncated: bool,
    pub catalog: Freshness,
}

#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLink {
    /// `https://` only (threat T9).
    pub url: String,
    pub title: Option<String>,
}

#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLocation {
    pub forge: String,
    pub slug: String,
    pub confirmed: bool,
    pub visibility: Option<String>,
    pub default_branch: Option<String>,
    pub head: Option<String>,
    pub archived: Option<bool>,
    /// The repository on its forge, `https://` only.
    pub url: Option<String>,
    /// `forge:owner/repo` this location mirrors.
    pub mirror_of: Option<String>,
    /// `forge:owner/repo` whose commit this one is not at (check `mirror`).
    pub behind: Option<String>,
}

/// One project. A project that is not ready shows its reason and its
/// message, and nothing else (RFC 0007 §4.5).
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub namespace: String,
    pub name: String,
    pub team: Option<String>,
    /// RFC 0018 §4.2: the team's contact, as text; a link only when it is
    /// `https://` (the page applies `safeHref`). Carried by the `Component`,
    /// so shown even when the Exploitation tab is refused.
    pub contact: Option<String>,
    pub ready: Option<bool>,
    pub reason: Option<String>,
    pub message: Option<String>,
    /// `team` or `public`.
    pub visibility: Option<String>,
    pub shared_with: Vec<String>,
    /// Warnings (`LocationNotConfirmed`, `UnknownTeam`): their messages.
    pub warnings: Vec<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub lifecycle: Option<String>,
    pub system: Option<String>,
    pub tags: Vec<String>,
    pub links: Vec<ProjectLink>,
    /// RFC 0018 §4.2: the first of `links` titled `runbook`, `https://`
    /// only; derived from the descriptor, never a field of its own.
    pub runbook: Option<String>,
    pub locations: Vec<ProjectLocation>,
    /// Déploiement tab: the Argo CD Applications of the project.
    pub deployments: Vec<ProjectDeployment>,
    /// RFC 0017: the facets left out of the 32 shown.
    pub facets_omitted: Option<FacetsOmittedView>,
    /// The checks read in this object (RFC 0008 §4.2): the health is
    /// their count, for what the viewer could read.
    pub checks: Vec<ProjectCheck>,
    /// Code tab (RFC 0008 phase 2): tools and images, each with its source.
    pub technologies: Vec<ProjectTechnology>,
    /// The end-of-life data (`support`, `eolFrom`, `runtime-eol`) is in
    /// this answer: its source is credited on the page.
    pub eol_shown: bool,
    /// The Build tab (RFC 0008 §4.4), when the apiserver let the viewer
    /// read it; absent otherwise: the tab is not shown, and its checks are
    /// not counted.
    pub build: Option<ProjectBuild>,
    /// Interfaces tab (RFC 0008 phase 4): the declared interfaces, never
    /// their definition.
    pub interfaces: Vec<ProjectInterface>,
    /// The hosts of the `IngressRoute`s tied to the project.
    pub exposed_hosts: Vec<String>,
    /// The Exploitation tab (RFC 0008 phase 5), when the apiserver let the
    /// viewer read it; absent otherwise (the tab is not shown).
    pub operations: Option<ProjectOperations>,
    /// RFC 0020 §6.4: the plugins' tabs the viewer may read
    /// (`<plugin>.<tab>`), read with `/panels/{plugin}/{tab}`.
    pub panels: Vec<String>,
}

/// `readable`, `unreadable` or `unknown` (check `api-spec`).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InterfaceSpec {
    Readable,
    Unreadable,
    Unknown,
}

/// One `kind: API` of the project's descriptor.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInterface {
    pub name: String,
    /// `openapi`, `asyncapi`, `graphql`, `grpc`, or what the team wrote.
    #[serde(rename = "type")]
    pub type_: String,
    pub lifecycle: String,
    pub owner: String,
    /// The path in the repository its definition was read at.
    pub path: Option<String>,
    /// A definition given as a URL: a link, never downloaded (`https://` only).
    pub link: Option<String>,
    pub spec: InterfaceSpec,
}

/// The Exploitation tab (RFC 0008 phase 5, RFC 0018): the links of the
/// tools of a project or a brick, built by the operator, never called.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOperations {
    /// Deprecated, removed in 0.9.0: the first of `links`. `https://` only;
    /// absent when the operator could not build one.
    pub dashboard_url: Option<String>,
    /// In the operator's configured order, 8 at most (RFC 0018 §4.4).
    pub links: Vec<OperationsLinkView>,
    /// RFC 0019 §4.4: the firing alerts, critical first then the oldest;
    /// read under the tab's rights, never from a public copy.
    pub alerts: Vec<AlertView>,
    /// Alerts past the 16 shown.
    pub alerts_truncated: u32,
    /// Alerts of this namespace attached to no component: a count, no text.
    pub alerts_unmatched: u32,
    /// Silent sources: since when, a short cause.
    pub alert_conditions: Vec<AlertConditionView>,
    /// Each source the index knows, with its reading time (`alerts:<id>`).
    pub alert_sources: Vec<AlertSourceView>,
    /// RFC 0017 §4.4: what changed, per deployed commit (4 at most), read
    /// under the tab's rights (T3); text only (T1).
    pub changes: Vec<ChangeView>,
    /// `ChangelogUnreadable`: a `CHANGELOG.md` too large, binary or not
    /// UTF-8.
    pub change_conditions: Vec<ChangeConditionView>,
}

/// What one deployed commit brought (RFC 0017 §4.4).
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangeView {
    /// The Applications that run this commit.
    pub applications: Vec<String>,
    /// Absent: no `CHANGELOG.md` at the commit, and no release of its tag.
    pub source: Option<ChangeSourceView>,
    /// `commit`: the deployed section is « contained », never « deployed ».
    pub via: DeployViaView,
    pub commit: String,
    pub tracked_ref: Option<String>,
    /// From the deployed version to `trackedRef`, `https://` only.
    pub compare_url: Option<String>,
    pub deployed: Option<ChangeSectionView>,
    /// Newest first, 5 at most.
    pub pending: Vec<ChangeSectionView>,
    pub pending_truncated: bool,
}

/// `changelog` (`CHANGELOG.md`) or `release` (the forge's release).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ChangeSourceView {
    Changelog,
    Release,
}

/// A section of a changelog: text, to show as text.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
pub struct ChangeSectionView {
    pub title: String,
    pub body: String,
}

/// `ChangelogUnreadable`: which file, and why.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangeConditionView {
    pub reason: String,
    pub message: String,
}

fn change_view(c: &catalog_api::Change) -> Option<ChangeView> {
    let section = |s: &catalog_api::ChangeSection| ChangeSectionView {
        title: s.title.clone(),
        body: s.body.clone(),
    };
    Some(ChangeView {
        applications: c.applications.clone(),
        source: match c.source {
            Some(catalog_api::ChangeSource::Changelog) => Some(ChangeSourceView::Changelog),
            Some(catalog_api::ChangeSource::Release) => Some(ChangeSourceView::Release),
            _ => None,
        },
        via: match c.via {
            DeployVia::Commit => DeployViaView::Commit,
            DeployVia::Image => DeployViaView::Image,
            DeployVia::Chart => DeployViaView::Chart,
            DeployVia::Unknown => return None,
        },
        commit: c.commit.clone(),
        tracked_ref: c.tracked_ref.clone(),
        compare_url: c
            .compare_url
            .as_deref()
            .and_then(safe_link)
            .map(str::to_owned),
        deployed: c.deployed.as_ref().map(section),
        pending: c
            .pending
            .iter()
            .take(catalog_api::MAX_PENDING)
            .map(section)
            .collect(),
        pending_truncated: c.pending_truncated,
    })
}

/// `critical`, `warning`, `info` or `unknown`.
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AlertLevel {
    Critical,
    Warning,
    Info,
    Unknown,
}

/// One firing alert: text; its link `https://` only (T6).
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlertView {
    pub source: String,
    pub name: String,
    pub severity: AlertLevel,
    pub since: String,
    pub summary: Option<String>,
    pub link: Option<String>,
    /// Kept from before: its source does not answer.
    pub stale: bool,
}

/// `AlertSourceUnreachable` of one source.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlertConditionView {
    /// The source's id.
    pub source: String,
    /// `Unreachable` or `SecretUnreadable`.
    pub reason: String,
    /// The short cause, never a URL.
    pub cause: String,
    pub since: Option<String>,
}

/// One alert source as the index dates it.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlertSourceView {
    pub id: String,
    pub read_at: String,
    /// Read less than three resyncs ago.
    pub fresh: bool,
}

impl ProjectOperations {
    /// The alert sources of the index (RFC 0019 decision 10), only when the
    /// tab has alerts, conditions, or the operator beats some.
    pub(crate) fn with_sources(
        mut self,
        index: Option<&catalog_api::CatalogIndex>,
        now: Timestamp,
    ) -> Self {
        let Some(index) = index else {
            return self;
        };
        let resync = i64::try_from(index.resync_seconds).unwrap_or(i64::MAX);
        let max = jiff::SignedDuration::from_secs(
            resync.saturating_mul(catalog_api::STALE_AFTER_RESYNCS),
        );
        self.alert_sources = index
            .heartbeat
            .iter()
            .filter_map(|(k, at)| {
                Some(AlertSourceView {
                    id: k.strip_prefix(catalog_api::BEAT_ALERTS_PREFIX)?.to_owned(),
                    read_at: at.to_string(),
                    fresh: now.duration_since(*at) <= max,
                })
            })
            .collect();
        self
    }
}

/// One link of the Exploitation tab: `https://` only (threat T9).
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OperationsLinkView {
    pub title: String,
    pub url: String,
}

impl From<&CatalogOperations> for ProjectOperations {
    fn from(o: &CatalogOperations) -> Self {
        let status = o.status.as_ref();
        Self {
            dashboard_url: status
                .and_then(|s| s.dashboard_url.as_deref())
                .and_then(safe_link)
                .map(str::to_owned),
            links: status
                .into_iter()
                .flat_map(|s| s.links.iter())
                .take(catalog_api::MAX_OPERATIONS_LINKS)
                .filter_map(|l| {
                    safe_link(&l.url).map(|u| OperationsLinkView {
                        title: l.title.clone(),
                        url: u.to_owned(),
                    })
                })
                .collect(),
            alerts: status
                .into_iter()
                .flat_map(|s| s.alerts.iter())
                .take(catalog_domain::alerts::MAX_ALERTS)
                .map(|a| AlertView {
                    source: a.source.clone(),
                    name: a.name.clone(),
                    severity: match a.severity {
                        catalog_api::AlertSeverity::Critical => AlertLevel::Critical,
                        catalog_api::AlertSeverity::Warning => AlertLevel::Warning,
                        catalog_api::AlertSeverity::Info => AlertLevel::Info,
                        catalog_api::AlertSeverity::Unknown => AlertLevel::Unknown,
                    },
                    since: a.since.clone(),
                    summary: a.summary.clone(),
                    link: a.link.as_deref().and_then(safe_link).map(str::to_owned),
                    stale: a.stale,
                })
                .collect(),
            alerts_truncated: status.map_or(0, |s| s.alerts_truncated),
            alerts_unmatched: status.map_or(0, |s| s.alerts_unmatched),
            alert_conditions: status
                .into_iter()
                .flat_map(|s| s.alert_conditions.iter())
                .filter(|c| c.type_ == catalog_domain::alerts::UNREACHABLE)
                .take(catalog_domain::alerts::MAX_SOURCES)
                .map(|c| {
                    let (source, cause) = c.message.split_once(": ").unwrap_or(("", &c.message));
                    AlertConditionView {
                        source: source.to_owned(),
                        reason: c.reason.clone(),
                        cause: cause.to_owned(),
                        since: c.last_transition_time.clone(),
                    }
                })
                .collect(),
            alert_sources: Vec::new(),
            changes: status
                .into_iter()
                .flat_map(|s| s.changes.iter())
                .take(catalog_api::MAX_CHANGES)
                .filter_map(change_view)
                .collect(),
            change_conditions: status
                .into_iter()
                .flat_map(|s| s.change_conditions.iter())
                .filter(|c| c.type_ == catalog_api::reason::CHANGELOG_UNREADABLE)
                .take(8)
                .map(|c| ChangeConditionView {
                    reason: c.reason.clone(),
                    message: c.message.clone(),
                })
                .collect(),
        }
    }
}

/// The Exploitation tab of `namespace/name`, as the viewer may read it: in
/// its namespace, else its public copy. A refusal is no tab.
pub(crate) async fn read_operations(
    client: &KubeClient,
    public: &str,
    namespace: &str,
    name: &str,
) -> Result<Option<ProjectOperations>, ApiError> {
    let candidates = [
        (namespace, tab_object_name(TargetKind::Component, name)),
        (
            public,
            tab_object_name(TargetKind::Component, &format!("{namespace}.{name}")),
        ),
    ];
    for (ns, object) in candidates {
        let Some(object) = object else { continue };
        match client.get_operations(ns, &object).await {
            Ok(o) => {
                let mut tab = ProjectOperations::from(&o);
                // RFC 0019 T11: never an alert from a public copy, whoever wrote it.
                if ns == public {
                    tab.alerts.clear();
                    tab.alert_conditions.clear();
                    tab.alerts_truncated = 0;
                    tab.alerts_unmatched = 0;
                }
                return Ok(Some(tab));
            }
            Err(e) => refused_or(&e)?,
        }
    }
    Ok(None)
}

/// `failure`, `pending`, `other` or `success`.
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BuildState {
    Failure,
    Pending,
    Other,
    Success,
}

/// One status of the head commit. Its name is text; its link leads to the
/// forge, which applies its own rights (threat T7, §6.P.11).
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BuildStatus {
    pub name: String,
    pub state: BuildState,
    /// Its name holds a word of the operator's `lint_contexts`.
    pub lint: bool,
    pub date: Option<String>,
    /// `https://` only.
    pub link: Option<String>,
}

/// The Build tab of a project or a brick: the statuses of the head commit
/// of its default branch, and the `ci` and `lint` checks.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBuild {
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub statuses: Vec<BuildStatus>,
    pub checks: Vec<ProjectCheck>,
    /// The forge refused the statuses to the operator
    /// (`ForgePermissionMissing`): not the same as a project without CI.
    pub permission_missing: bool,
}

impl From<&CatalogBuild> for ProjectBuild {
    fn from(b: &CatalogBuild) -> Self {
        let status = b.status.clone().unwrap_or_default();
        Self {
            branch: status.head.as_ref().map(|h| h.branch.clone()),
            commit: status.head.as_ref().map(|h| h.commit.clone()),
            statuses: status
                .statuses
                .iter()
                .map(|s| BuildStatus {
                    name: s.name.clone(),
                    state: match s.state {
                        StatusState::Failure => BuildState::Failure,
                        StatusState::Pending => BuildState::Pending,
                        StatusState::Other => BuildState::Other,
                        StatusState::Success => BuildState::Success,
                    },
                    lint: s.lint,
                    date: s.date.clone(),
                    link: s.link.as_deref().and_then(safe_link).map(str::to_owned),
                })
                .collect(),
            checks: status.checks.iter().map(ProjectCheck::from).collect(),
            permission_missing: status
                .conditions
                .iter()
                .any(|c| c.type_ == reason::FORGE_PERMISSION_MISSING),
        }
    }
}

/// The Build tab of `namespace/name`, as the viewer may read it: in its
/// namespace, else its public copy (`component.<namespace>.<name>`). A
/// refusal is no tab (RFC 0008 §5.4).
pub(crate) async fn read_build(
    client: &KubeClient,
    public: &str,
    namespace: &str,
    name: &str,
) -> Result<Option<ProjectBuild>, ApiError> {
    let candidates = [
        (namespace, tab_object_name(TargetKind::Component, name)),
        (
            public,
            tab_object_name(TargetKind::Component, &format!("{namespace}.{name}")),
        ),
    ];
    for (ns, object) in candidates {
        let Some(object) = object else { continue };
        match client.get_build(ns, &object).await {
            Ok(b) => return Ok(Some(ProjectBuild::from(&b))),
            Err(e) => refused_or(&e)?,
        }
    }
    Ok(None)
}

/// What endoflife.date says of a version.
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TechSupport {
    Maintained,
    Eol,
    Unknown,
}

/// A tool or an image of the project, as its repository says it.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTechnology {
    pub name: String,
    /// Exact, asked (`latest`), or the image's tag.
    pub version: String,
    /// The kind of file it was read from: `mise.lock`, `mise.toml`,
    /// `Containerfile`, `Dockerfile`, `package.json`, or
    /// `catalog-info.yaml` (annotation); see `path` for where.
    pub source: String,
    /// The endoflife.date product it is judged against.
    pub product: Option<String>,
    /// Absent: not judged, or the end-of-life data is not shown.
    pub support: Option<TechSupport>,
    /// End of life of its cycle, `YYYY-MM-DD`.
    pub eol_from: Option<String>,
    /// RFC 0014: the file's path when not at the root (`ui/package.json`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// `todo`, `watch`, `unknown` or `ok` (RFC 0008 §4.2).
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum CheckState {
    Todo,
    Watch,
    Unknown,
    Ok,
}

/// A check as the operator wrote it: the sentence and the gesture are the
/// page's, from `name` and `reason`.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCheck {
    pub name: String,
    pub value: CheckState,
    /// A code: `Degraded`, `OutOfSync`, ...
    pub reason: String,
    /// What it is about, in English.
    pub message: String,
}

impl From<&Check> for ProjectCheck {
    fn from(c: &Check) -> Self {
        Self {
            name: c.name.clone(),
            value: match c.value {
                CheckValue::Todo => CheckState::Todo,
                CheckValue::Watch => CheckState::Watch,
                CheckValue::Unknown => CheckState::Unknown,
                CheckValue::Ok => CheckState::Ok,
            },
            reason: c.reason.clone(),
            message: c.message.clone(),
        }
    }
}

/// A check in the list: what a row's mark needs, not its reason.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckMark {
    pub name: String,
    pub value: CheckState,
}

impl From<&Check> for CheckMark {
    fn from(c: &Check) -> Self {
        let ProjectCheck { name, value, .. } = ProjectCheck::from(c);
        Self { name, value }
    }
}

/// One Application that deploys the project.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDeployment {
    /// `argocd`.
    pub source: String,
    pub name: String,
    pub sync: Option<String>,
    pub health: Option<String>,
    /// `https://` only (threat T9).
    pub link: Option<String>,
    /// RFC 0017: the commit of its last deployment (`status.history`).
    pub revision: Option<String>,
    pub deployed_at: Option<String>,
    pub via: Option<DeployViaView>,
    pub state: Option<DeployStateView>,
    pub state_reason: Option<DeployReasonView>,
    /// The branch, pinned commit or tag it follows.
    pub tracked_ref: Option<String>,
    /// `trackedRef` is a commit or a tag, compared with the default branch.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub pinned: bool,
    /// The compare page on the forge, `https://` only; when behind.
    pub compare_url: Option<String>,
    /// Path 2: the repository's tag it runs (and its commit).
    pub deployed: Option<DeployedView>,
    /// Path 2: the stable tags above it, highest first (16 at most).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub newer_tags: Vec<String>,
    /// Path 2: several versions in this Application; the highest shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub mixed: bool,
}

/// What a path-2 Application runs (RFC 0017 §4.4).
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeployedView {
    pub tag: Option<String>,
    pub commit: Option<String>,
}

fn ready_of(c: &Component) -> (Option<bool>, Option<String>, Option<String>) {
    match c.status.as_ref().and_then(|s| s.ready()) {
        Some(r) => (
            Some(r.status == "True"),
            Some(r.reason.clone()),
            Some(r.message.clone()),
        ),
        None => (None, None, None),
    }
}

/// Where a project was declared: a public copy (`catalog-public/<ns>.<name>`,
/// RFC 0007 §5.5) stands for its source, so the page shows it once, under
/// its team's namespace, and its link leads back to the copy if needed.
pub(crate) fn origin(c: &Component) -> (String, String) {
    let labels = c.labels();
    labels
        .get(LABEL_ORIGIN)
        .filter(|o| *o == ORIGIN_PUBLISHED)
        .and_then(|_| labels.get(LABEL_SOURCE))
        .and_then(|s| s.split_once('.'))
        .map_or_else(
            || (c.namespace().unwrap_or_default(), c.name_any()),
            |(ns, name)| (ns.to_owned(), name.to_owned()),
        )
}

fn summary(
    c: &Component,
    shared: bool,
    build: Option<&CatalogBuild>,
    show_eol: bool,
) -> ProjectSummary {
    let (ready, reason, _) = ready_of(c);
    let status = c.status.as_ref().filter(|_| ready == Some(true));
    let descriptor = status.and_then(|s| s.descriptor.as_ref());
    let (namespace, name) = origin(c);
    ProjectSummary {
        description: descriptor.and_then(|d| d.description.clone()),
        type_: descriptor.and_then(|d| d.type_.clone()),
        lifecycle: descriptor.and_then(|d| d.lifecycle.clone()),
        system: descriptor.and_then(|d| d.system.clone()),
        head: status.and_then(|s| {
            s.locations
                .iter()
                .find(|l| l.confirmed)
                .and_then(|l| l.head.clone())
        }),
        checks: status
            .map(|s| {
                s.checks
                    .iter()
                    .filter(|c| show_eol || c.name != RUNTIME_EOL)
                    .map(CheckMark::from)
                    .collect()
            })
            .unwrap_or_default(),
        build: build.and_then(|b| b.status.as_ref()).map(|s| BuildCounts {
            statuses: u32::try_from(s.statuses.len()).unwrap_or(u32::MAX),
            failed: s.failed.unwrap_or(0),
            pending: s.pending.unwrap_or(0),
        }),
        namespace,
        name,
        team: c.status.as_ref().and_then(|s| s.team.clone()),
        title: status
            .and_then(|s| s.descriptor.as_ref())
            .map(|d| d.title.clone()),
        ready,
        reason,
        forges: status
            .map(|s| {
                let set: BTreeSet<String> = s
                    .locations
                    .iter()
                    .filter(|l| l.confirmed)
                    .map(|l| l.forge.clone())
                    .collect();
                set.into_iter().collect()
            })
            .unwrap_or_default(),
        shared,
        descriptor_name: descriptor.and_then(|d| d.name.clone()),
        relations: status
            .map(|s| s.relations.iter().filter_map(ProjectRelation::of).collect())
            .unwrap_or_default(),
        apis: status
            .map(|s| s.interfaces.iter().map(|i| i.name.clone()).collect())
            .unwrap_or_default(),
        facets: status
            .map(|s| {
                s.facets
                    .iter()
                    .map(|f| ProjectFacet {
                        source: f.source.as_str().to_owned(),
                        name: f.name.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        repo_keys: status
            .map(|s| {
                let mut keys = catalog_domain::deploy::project_repos(s);
                keys.sort();
                keys.dedup();
                keys.truncate(8);
                keys
            })
            .unwrap_or_default(),
        deploy: status
            .map(|s| {
                s.facets
                    .iter()
                    .filter(|f| f.source == catalog_api::Source::Argocd)
                    .take(catalog_api::MAX_FACETS)
                    .map(|f| DeploySummary {
                        name: f.name.clone(),
                        state: f.state.map(DeployStateView::from),
                        version: f
                            .deployed
                            .as_ref()
                            .and_then(|d| d.tag.clone())
                            .or_else(|| f.revision.as_ref().map(|r| r.chars().take(7).collect())),
                        deployed_at: f.deployed_at.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        facets_omitted: status
            .and_then(|s| s.facets_omitted)
            .map(FacetsOmittedView::from),
    }
}

impl From<catalog_api::FacetsOmitted> for FacetsOmittedView {
    fn from(o: catalog_api::FacetsOmitted) -> Self {
        Self {
            total: o.total,
            up_to_date: o.up_to_date,
        }
    }
}

impl From<&Component> for Project {
    fn from(c: &Component) -> Self {
        let (ready, reason, message) = ready_of(c);
        let (namespace, name) = origin(c);
        let mut p = Self {
            namespace,
            name,
            team: c.status.as_ref().and_then(|s| s.team.clone()),
            contact: c.status.as_ref().and_then(|s| s.contact.clone()),
            ready,
            reason,
            message,
            visibility: None,
            shared_with: Vec::new(),
            warnings: Vec::new(),
            title: None,
            description: None,
            type_: None,
            lifecycle: None,
            system: None,
            tags: Vec::new(),
            links: Vec::new(),
            runbook: None,
            locations: Vec::new(),
            deployments: Vec::new(),
            facets_omitted: None,
            checks: Vec::new(),
            technologies: Vec::new(),
            eol_shown: true,
            build: None,
            interfaces: Vec::new(),
            exposed_hosts: Vec::new(),
            operations: None,
            panels: Vec::new(),
        };
        let Some(status) = c.status.as_ref().filter(|_| ready == Some(true)) else {
            return p;
        };
        p.visibility = Some(match c.spec.visibility {
            Visibility::Team => "team".into(),
            Visibility::Public => "public".into(),
        });
        p.shared_with.clone_from(&c.spec.shared_with);
        p.warnings = status
            .conditions
            .iter()
            .filter(|c| c.type_ != catalog_api::READY)
            .map(|c| c.message.clone())
            .collect();
        if let Some(d) = &status.descriptor {
            p.title = Some(d.title.clone());
            p.description.clone_from(&d.description);
            p.type_.clone_from(&d.type_);
            p.lifecycle.clone_from(&d.lifecycle);
            p.system.clone_from(&d.system);
            p.tags.clone_from(&d.tags);
            p.runbook = catalog_domain::operations::runbook(d)
                .and_then(safe_link)
                .map(str::to_owned);
            p.links = d
                .links
                .iter()
                .filter_map(|l| {
                    safe_link(&l.url).map(|u| ProjectLink {
                        url: u.to_owned(),
                        title: l.title.clone(),
                    })
                })
                .collect();
        }
        p.locations = status
            .locations
            .iter()
            .map(|l| ProjectLocation {
                forge: l.forge.clone(),
                slug: l.slug.clone(),
                confirmed: l.confirmed,
                visibility: l.visibility.clone(),
                default_branch: l.default_branch.clone(),
                head: l.head.clone(),
                archived: l.archived,
                url: l.url.as_deref().and_then(safe_link).map(str::to_owned),
                mirror_of: l.mirror_of.clone(),
                behind: l.behind.clone(),
            })
            .collect();
        p.deployments = status
            .facets
            .iter()
            .map(|f| ProjectDeployment {
                source: f.source.as_str().to_owned(),
                name: f.name.clone(),
                sync: f.sync.clone(),
                health: f.health.clone(),
                link: f.link.as_deref().and_then(safe_link).map(str::to_owned),
                revision: f.revision.clone(),
                deployed_at: f.deployed_at.clone(),
                via: f.via.and_then(|v| match v {
                    DeployVia::Commit => Some(DeployViaView::Commit),
                    DeployVia::Image => Some(DeployViaView::Image),
                    DeployVia::Chart => Some(DeployViaView::Chart),
                    DeployVia::Unknown => None,
                }),
                state: f.state.map(DeployStateView::from),
                state_reason: f.state_reason.and_then(|r| match r {
                    DeployStateReason::NoProjectSource => Some(DeployReasonView::NoProjectSource),
                    DeployStateReason::TooManyRefs => Some(DeployReasonView::TooManyRefs),
                    DeployStateReason::RefInvalid => Some(DeployReasonView::RefInvalid),
                    DeployStateReason::TagNotFound => Some(DeployReasonView::TagNotFound),
                    DeployStateReason::NotSemver => Some(DeployReasonView::NotSemver),
                    DeployStateReason::TagsForbidden => Some(DeployReasonView::TagsForbidden),
                    DeployStateReason::Unknown => None,
                }),
                tracked_ref: f.tracked_ref.clone(),
                pinned: f.pinned,
                compare_url: f
                    .compare_url
                    .as_deref()
                    .and_then(safe_link)
                    .map(str::to_owned),
                deployed: f.deployed.as_ref().map(|d| DeployedView {
                    tag: d.tag.clone(),
                    commit: d.commit.clone(),
                }),
                newer_tags: f.newer_tags.clone(),
                mixed: f.mixed,
            })
            .collect();
        p.facets_omitted = status.facets_omitted.map(FacetsOmittedView::from);
        p.checks = status.checks.iter().map(ProjectCheck::from).collect();
        p.technologies = status
            .technologies
            .iter()
            .map(|t| ProjectTechnology {
                name: t.name.clone(),
                version: t.version.clone(),
                source: t.source.file().to_owned(),
                product: t.product.clone(),
                support: t.support.map(|s| match s {
                    Support::Maintained => TechSupport::Maintained,
                    Support::Eol => TechSupport::Eol,
                    Support::Unknown => TechSupport::Unknown,
                }),
                eol_from: t.eol_from.clone(),
                path: t.path.clone(),
            })
            .collect();
        p.interfaces = status
            .interfaces
            .iter()
            .map(|i| ProjectInterface {
                name: i.name.clone(),
                type_: i.type_.clone(),
                lifecycle: i.lifecycle.clone(),
                owner: i.owner.clone(),
                path: i.path.clone(),
                link: i.link.as_deref().and_then(safe_link).map(str::to_owned),
                spec: match i.spec {
                    SpecState::Readable => InterfaceSpec::Readable,
                    SpecState::Unreadable => InterfaceSpec::Unreadable,
                    SpecState::Unknown => InterfaceSpec::Unknown,
                },
            })
            .collect();
        p.exposed_hosts.clone_from(&status.exposed_hosts);
        p
    }
}

impl Project {
    /// Leaves endoflife.date's data out unless `show` (`[catalog]
    /// show_eol`, RFC 0008 §15: its licence is to confirm before display).
    pub(crate) fn eol(mut self, show: bool) -> Self {
        if !show {
            self.checks.retain(|c| c.name != RUNTIME_EOL);
            for t in &mut self.technologies {
                t.support = None;
                t.eol_from = None;
            }
        }
        self.eol_shown = show;
        self
    }
}

pub(crate) fn client(state: &AppState, viewer: &Viewer) -> Result<KubeClient, ApiError> {
    KubeClient::for_viewer(state.clients.as_ref(), viewer).map_err(|e| {
        tracing::warn!(error = %e, "relay client");
        ApiError::Internal
    })
}

/// A refusal (`404`) is an empty answer here; anything else stops the page.
pub(crate) fn refused_or(err: &kube::Error) -> Result<(), ApiError> {
    match ApiError::from_kube(err) {
        ApiError::NotFound => Ok(()),
        other => Err(other),
    }
}

/// The names the viewer may `get` on `components` in `namespace` (100 at
/// most; `true` when more were cut).
async fn shared_names(
    client: &KubeClient,
    namespace: &str,
) -> Result<(Vec<String>, bool), ApiError> {
    let status = match client.own_rules(namespace).await {
        Ok(s) => s,
        Err(e) => {
            refused_or(&e)?;
            return Ok((Vec::new(), false));
        }
    };
    let names: BTreeSet<String> = status
        .resource_rules
        .iter()
        .filter(|r| {
            let any = |v: &Option<Vec<String>>, want: &str| {
                v.as_ref()
                    .is_some_and(|v| v.iter().any(|x| x == want || x == "*"))
            };
            any(&r.api_groups, catalog_api::GROUP)
                && any(&r.resources, "components")
                && r.verbs.iter().any(|v| v == "get" || v == "*")
        })
        .flat_map(|r| r.resource_names.clone().unwrap_or_default())
        .collect();
    let cut = names.len() > MAX_SHARED;
    Ok((names.into_iter().take(MAX_SHARED).collect(), cut))
}

/// The projects the viewer may read: their team's, those shared with them, the public ones
#[utoipa::path(
    get,
    path = "/components",
    tag = "catalog",
    responses(
        (status = 200, description = "The projects the apiserver lets the viewer read", body = ProjectPage),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn list_components(
    State(state): State<AppState>,
    viewer: Viewer,
) -> Result<Json<ProjectPage>, ApiError> {
    let client = client(&state, &viewer)?;
    let public = state.public_namespace.as_str();
    let mut items = Vec::new();
    let mut truncated = false;
    match client.list_components(public).await {
        Ok(list) => {
            truncated |= list.metadata.continue_.is_some_and(|c| !c.is_empty());
            items.extend(
                list.items
                    .iter()
                    .map(|c| summary(c, false, None, state.show_eol)),
            );
        }
        Err(e) => refused_or(&e)?,
    }
    let index = read_index(&client, public).await;
    let teams = index
        .as_ref()
        .map(|i| i.team_namespaces.clone())
        .unwrap_or_default();
    // Two reads done (the public list, the index).
    let mut budget = MAX_READS.saturating_sub(2);
    'teams: for ns in &teams {
        let Some(left) = budget.checked_sub(1) else {
            truncated = true;
            break;
        };
        budget = left;
        match client.list_components(ns).await {
            Ok(list) => {
                truncated |= list.metadata.continue_.is_some_and(|c| !c.is_empty());
                // One more read per team, never per project (RFC 0013):
                // the Build objects of the namespace, when the viewer
                // reads them.
                let builds = match budget.checked_sub(1) {
                    Some(left) => {
                        budget = left;
                        match client.list_builds(ns).await {
                            Ok(b) => b.items,
                            Err(e) => {
                                refused_or(&e)?;
                                Vec::new()
                            }
                        }
                    }
                    None => {
                        truncated = true;
                        Vec::new()
                    }
                };
                items.extend(
                    list.items.iter().map(|c| {
                        summary(c, false, build_of(&builds, &c.name_any()), state.show_eol)
                    }),
                );
            }
            Err(e) => {
                refused_or(&e)?;
                budget = budget.saturating_sub(1);
                let (names, cut) = shared_names(&client, ns).await?;
                truncated |= cut;
                for name in names {
                    let Some(left) = budget.checked_sub(1) else {
                        truncated = true;
                        break 'teams;
                    };
                    budget = left;
                    match client.get_component(ns, &name).await {
                        Ok(c) => items.push(summary(&c, true, None, state.show_eol)),
                        Err(e) => refused_or(&e)?,
                    }
                }
            }
        }
    }
    // A public copy and its declaration, both readable: shown once, the
    // one not read through a share first (`false < true`).
    items.sort_by(|a, b| (&a.namespace, &a.name, a.shared).cmp(&(&b.namespace, &b.name, b.shared)));
    items.dedup_by(|a, b| a.namespace == b.namespace && a.name == b.name);
    Ok(Json(ProjectPage {
        items,
        truncated,
        catalog: freshness_of(index.as_ref(), Timestamp::now()),
    }))
}

/// A DNS label (namespace) or subdomain (name), checked before relaying.
pub(crate) fn dns(s: &str, max: usize, dots: bool) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || (dots && c == '.'))
        && !s.starts_with(['-', '.'])
        && !s.ends_with(['-', '.'])
}

/// One project, read in its namespace, then as a public copy; `404` if both are refused
#[utoipa::path(
    get,
    path = "/components/{namespace}/{name}",
    tag = "catalog",
    params(
        ("namespace" = String, Path, description = "The project's namespace"),
        ("name" = String, Path, description = "The project's name"),
    ),
    responses(
        (status = 200, description = "The project", body = Project),
        (status = 400, description = "Not a namespace or object name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Absent, or refused by the apiserver", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_component(
    State(state): State<AppState>,
    viewer: Viewer,
    Path((namespace, name)): Path<(String, String)>,
) -> Result<Json<Project>, ApiError> {
    if !dns(&namespace, 63, false) || !dns(&name, 253, true) {
        return Err(ApiError::BadRequest);
    }
    let client = client(&state, &viewer)?;
    let mut project = match client.get_component(&namespace, &name).await {
        Ok(c) => Project::from(&c).eol(state.show_eol),
        Err(e) => {
            refused_or(&e)?;
            // RFC 0007 §5.4: the public copy, `catalog-public/<namespace>.<name>`.
            let copy = format!("{namespace}.{name}");
            if copy.len() > 253 {
                return Err(ApiError::NotFound);
            }
            client
                .get_component(&state.public_namespace, &copy)
                .await
                .map(|c| Project::from(&c).eol(state.show_eol))
                .map_err(|e| ApiError::from_kube(&e))?
        }
    };
    // A project not ready has no tab at all (RFC 0007 §4.5).
    if project.ready == Some(true) {
        // Two independent reads (RFC 0008 §5.4): side by side, not one after the other.
        let (build, operations, index, panels) = tokio::join!(
            read_build(&client, &state.public_namespace, &namespace, &name),
            read_operations(&client, &state.public_namespace, &namespace, &name),
            read_index(&client, &state.public_namespace),
            crate::routes::panels::readable_tabs(&client, &state.plugins, &namespace, &name),
        );
        project.build = build?;
        project.panels = panels?;
        project.operations = operations?.map(|o| o.with_sources(index.as_ref(), Timestamp::now()));
    }
    Ok(Json(project))
}

/// The Build tab of one project: `404` when absent or refused by the apiserver
#[utoipa::path(
    get,
    path = "/components/{namespace}/{name}/build",
    tag = "catalog",
    params(
        ("namespace" = String, Path, description = "The project's namespace"),
        ("name" = String, Path, description = "The project's name"),
    ),
    responses(
        (status = 200, description = "The Build tab", body = ProjectBuild),
        (status = 400, description = "Not a namespace or object name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Absent, or refused by the apiserver", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_component_build(
    State(state): State<AppState>,
    viewer: Viewer,
    Path((namespace, name)): Path<(String, String)>,
) -> Result<Json<ProjectBuild>, ApiError> {
    if !dns(&namespace, 63, false) || !dns(&name, 253, true) {
        return Err(ApiError::BadRequest);
    }
    let client = client(&state, &viewer)?;
    read_build(&client, &state.public_namespace, &namespace, &name)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}

#[cfg(test)]
mod tests {
    use catalog_api::{
        ComponentSpec, ComponentStatus, Condition, Descriptor, Link, LocationRef, LocationStatus,
    };

    use super::*;

    fn component(ready: bool) -> Component {
        let mut c = Component::new(
            "weebodevimage",
            ComponentSpec {
                locations: vec![LocationRef {
                    forge: "forgejo".into(),
                    slug: "batleforc-org/WeeboDevImage".into(),
                }],
                visibility: Visibility::Team,
                shared_with: vec!["mobile".into()],
                tabs: Default::default(),
            },
        );
        c.metadata.namespace = Some("team-weebo".into());
        c.status = Some(ComponentStatus {
            conditions: vec![Condition {
                type_: "Ready".into(),
                status: if ready { "True" } else { "False" }.into(),
                reason: if ready { "Ready" } else { "OwnerNotConfirmed" }.into(),
                message: "m".into(),
                last_transition_time: None,
            }],
            team: Some("weebo".into()),
            descriptor: Some(Descriptor {
                title: "<b>x</b>".into(),
                links: vec![Link {
                    url: "javascript:alert(1)".into(),
                    title: None,
                }],
                ..Descriptor::default()
            }),
            locations: vec![LocationStatus {
                forge: "forgejo".into(),
                slug: "batleforc-org/WeeboDevImage".into(),
                confirmed: true,
                url: Some("javascript:x".into()),
                ..LocationStatus::default()
            }],
            facets: vec![catalog_api::Facet {
                source: catalog_api::Source::Argocd,
                name: "image".into(),
                sync: None,
                health: Some("Degraded".into()),
                link: Some("javascript:x".into()),
                revision: Some("5129c0cf6a7b8c9d0e1f2a3b4c5d6e7f80912345".into()),
                deployed_at: Some("2026-12-02T23:10:04Z".into()),
                via: Some(DeployVia::Commit),
                state: Some(DeployState::Behind),
                state_reason: None,
                tracked_ref: Some("develop".into()),
                pinned: false,
                compare_url: Some("javascript:x".into()),
                deployed: None,
                newer_tags: Vec::new(),
                mixed: false,
            }],
            checks: vec![Check {
                name: "argocd".into(),
                value: CheckValue::Todo,
                reason: "Degraded".into(),
                message: "image is Unknown/Degraded".into(),
            }],
            ..ComponentStatus::default()
        });
        c
    }

    fn with_relations(ready: bool) -> Component {
        let mut c = component(ready);
        if let Some(s) = c.status.as_mut() {
            s.relations = vec![catalog_api::Relation {
                type_: RelationType::DependsOn,
                kind: RelationKind::Component,
                team: Some("mobile".into()),
                name: "secret-project".into(),
            }];
        }
        c
    }

    /// RFC 0014 T1: a summary carries the references as written and
    /// nothing of their target; a project not ready carries none.
    #[test]
    fn list_has_nothing_of_an_unlisted_project() {
        let s = summary(&with_relations(true), false, None, true);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(
            json["relations"],
            serde_json::json!([{"type": "dependsOn", "kind": "component", "team": "mobile", "name": "secret-project"}])
        );
        // No field names a target: only the reference written by the declarer.
        let text = json.to_string();
        assert_eq!(text.matches("secret-project").count(), 1);
        // RFC 0015: its system, from the same filtered descriptor.
        assert!(json.get("system").is_none());
        let mut with_system = with_relations(true);
        if let Some(d) = with_system
            .status
            .as_mut()
            .and_then(|s| s.descriptor.as_mut())
        {
            d.system = Some("infra".into());
        }
        assert_eq!(
            summary(&with_system, false, None, true).system.as_deref(),
            Some("infra")
        );
        let mut hidden = with_system.clone();
        if let Some(s) = hidden.status.as_mut() {
            s.conditions[0].status = "False".into();
        }
        assert_eq!(summary(&hidden, false, None, true).system, None);
        // Phase 2: the facets of a ready project, never of another.
        assert_eq!(
            json["facets"],
            serde_json::json!([{"source": "argocd", "name": "image"}])
        );
        let s = summary(&with_relations(false), false, None, true);
        assert!(s.relations.is_empty());
        assert!(s.facets.is_empty());
        assert!(serde_json::to_value(&s).unwrap().get("relations").is_none());
    }

    /// RFC 0017 §4.4: the list carries the repository keys and a short
    /// version per Application; the card the whole facet, its compare link
    /// `https://` only, and what the 32 left out.
    #[test]
    fn deployments_reach_the_list_and_the_card() {
        let mut c = component(true);
        if let Some(s) = c.status.as_mut() {
            s.locations[0].url = Some("https://git.weebo.poc/batleforc-org/WeeboDevImage".into());
            s.facets_omitted = Some(catalog_api::FacetsOmitted {
                total: 2,
                up_to_date: 2,
            });
        }
        let json = serde_json::to_value(summary(&c, false, None, true)).unwrap();
        assert_eq!(
            json["repoKeys"],
            serde_json::json!(["git.weebo.poc/batleforc-org/weebodevimage"])
        );
        assert_eq!(
            json["deploy"],
            serde_json::json!([{
                "name": "image", "state": "behind", "version": "5129c0c",
                "deployedAt": "2026-12-02T23:10:04Z"
            }])
        );
        assert_eq!(
            json["facetsOmitted"],
            serde_json::json!({"total": 2, "upToDate": 2})
        );
        let p = Project::from(&c);
        let d = &p.deployments[0];
        assert_eq!(d.state, Some(DeployStateView::Behind));
        assert_eq!(d.tracked_ref.as_deref(), Some("develop"));
        assert_eq!(d.compare_url, None, "never a non-https link");
        assert_eq!(
            p.facets_omitted,
            Some(FacetsOmittedView {
                total: 2,
                up_to_date: 2
            })
        );
        // Not ready: nothing of it.
        let s = summary(&component(false), false, None, true);
        assert!(s.repo_keys.is_empty() && s.deploy.is_empty());
    }

    /// RFC 0017 phase 2: on path 2 the list shows the tag, the card the
    /// tag, where it comes from, the newer tags and `mixed`.
    #[test]
    fn a_tag_reaches_the_list_and_the_card() {
        let mut c = component(true);
        if let Some(f) = c.status.as_mut().and_then(|s| s.facets.first_mut()) {
            f.revision = None;
            f.via = Some(DeployVia::Chart);
            f.deployed = Some(catalog_api::DeployedVersion {
                tag: Some("v0.3.0".into()),
                commit: Some("5129c0cf6a7b8c9d0e1f2a3b4c5d6e7f80912345".into()),
            });
            f.newer_tags = vec!["v0.7.0".into(), "v0.6.0".into()];
            f.mixed = true;
        }
        let s = summary(&c, false, None, true);
        assert_eq!(s.deploy[0].version.as_deref(), Some("v0.3.0"));
        let json = serde_json::to_value(Project::from(&c)).unwrap();
        let d = &json["deployments"][0];
        assert_eq!(d["via"], "chart");
        assert_eq!(d["deployed"]["tag"], "v0.3.0");
        assert_eq!(d["newerTags"], serde_json::json!(["v0.7.0", "v0.6.0"]));
        assert_eq!(d["mixed"], true);
    }

    /// RFC 0014 §13: a value written by a newer operator reads, and is
    /// left out of the answer instead of failing the whole list.
    #[test]
    fn unknown_enum_values_read() {
        let status: ComponentStatus = serde_json::from_value(serde_json::json!({
            "technologies": [{"name": "pnpm", "version": "10", "source": "CargoToml"}],
            "relations": [
                {"type": "Calls", "kind": "Component", "name": "a"},
                {"type": "DependsOn", "kind": "System", "name": "b"},
                {"type": "DependsOn", "kind": "Resource", "name": "forgejo"}
            ]
        }))
        .unwrap();
        assert_eq!(
            status.technologies[0].source,
            catalog_api::TechSource::Unknown
        );
        let kept: Vec<_> = status
            .relations
            .iter()
            .filter_map(ProjectRelation::of)
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].name, "forgejo");
    }

    /// A project that is not ready shows its reason and message only, even
    /// if its status still held something.
    #[test]
    fn a_project_not_ready_shows_nothing_but_its_reason() {
        let p = Project::from(&component(false));
        assert_eq!(p.ready, Some(false));
        assert_eq!(p.reason.as_deref(), Some("OwnerNotConfirmed"));
        assert_eq!(p.message.as_deref(), Some("m"));
        assert!(
            p.title.is_none()
                && p.checks.is_empty()
                && p.deployments.is_empty()
                && p.locations.is_empty()
                && p.shared_with.is_empty()
                && p.visibility.is_none()
        );
        let s = summary(&component(false), false, None, true);
        assert!(s.title.is_none() && s.forges.is_empty());
    }

    /// T9: links leave the API only if https; text is passed as is.
    #[test]
    fn only_https_links_leave_the_api() {
        let p = Project::from(&component(true));
        assert!(p.links.is_empty());
        assert_eq!(p.locations[0].url, None);
        assert_eq!(p.deployments[0].link, None);
        assert_eq!(p.checks[0].value, CheckState::Todo);
        assert_eq!(p.title.as_deref(), Some("<b>x</b>"));
        assert_eq!(
            summary(&component(true), true, None, true).forges,
            ["forgejo"]
        );
    }

    /// RFC 0018 §4.2: the runbook is derived from the descriptor's links,
    /// `https://` only; a `javascript:` one titled runbook is none.
    #[test]
    fn the_runbook_is_the_first_https_link_titled_runbook() {
        let mut c = component(true);
        let set = |c: &mut Component, links: Vec<Link>| {
            if let Some(d) = c.status.as_mut().and_then(|s| s.descriptor.as_mut()) {
                d.links = links;
            }
        };
        let link = |url: &str, title: &str| Link {
            url: url.into(),
            title: Some(title.into()),
        };
        set(&mut c, vec![link("javascript:alert(1)", "Runbook")]);
        assert_eq!(Project::from(&c).runbook, None);
        set(
            &mut c,
            vec![
                link("https://d/x", "Docs"),
                link("https://wiki.weebo.poc/rb", " RUNBOOK "),
            ],
        );
        assert_eq!(
            Project::from(&c).runbook.as_deref(),
            Some("https://wiki.weebo.poc/rb")
        );
    }

    /// RFC 0008 §15: endoflife.date's data leaves the API only when shown;
    /// the technologies themselves (read in the repository) always do.
    #[test]
    fn eol_data_is_left_out_unless_shown() {
        let mut c = component(true);
        let status = c.status.as_mut().unwrap();
        status.technologies = vec![catalog_api::Technology {
            name: "rust".into(),
            version: "1.84".into(),
            source: catalog_api::TechSource::Descriptor,
            product: Some("rust".into()),
            support: Some(Support::Eol),
            eol_from: Some("2025-02-20".into()),
            path: None,
        }];
        status.checks.push(Check {
            name: RUNTIME_EOL.into(),
            value: CheckValue::Todo,
            reason: "EolPastGrace".into(),
            message: String::new(),
        });
        let shown = Project::from(&c).eol(true);
        assert!(shown.eol_shown);
        assert_eq!(shown.technologies[0].support, Some(TechSupport::Eol));
        assert_eq!(shown.technologies[0].source, "catalog-info.yaml");
        assert_eq!(shown.checks.len(), 2);
        let hidden = Project::from(&c).eol(false);
        assert!(!hidden.eol_shown);
        let t = &hidden.technologies[0];
        assert_eq!(
            (t.version.as_str(), t.support, &t.eol_from),
            ("1.84", None, &None)
        );
        assert_eq!(hidden.checks.len(), 1);
        assert_eq!(hidden.checks[0].name, "argocd");
    }

    /// RFC 0007 §5.5: a public copy stands for its declaration; a copy
    /// label on an object that is not a copy changes nothing.
    #[test]
    fn a_public_copy_shows_as_its_declaration() {
        let mut copy = component(true);
        copy.metadata.namespace = Some("catalog-public".into());
        copy.metadata.name = Some("team-weebo.weebodevimage".into());
        copy.metadata.labels = Some(
            [
                (LABEL_ORIGIN.to_owned(), ORIGIN_PUBLISHED.to_owned()),
                (
                    LABEL_SOURCE.to_owned(),
                    "team-weebo.weebodevimage".to_owned(),
                ),
            ]
            .into(),
        );
        let s = summary(&copy, false, None, true);
        assert_eq!(
            (s.namespace.as_str(), s.name.as_str()),
            ("team-weebo", "weebodevimage")
        );
        assert_eq!(Project::from(&copy).namespace, "team-weebo");
        copy.metadata.labels = Some([(LABEL_SOURCE.to_owned(), "team-x.y".to_owned())].into());
        assert_eq!(
            summary(&copy, false, None, true).namespace,
            "catalog-public"
        );
    }

    /// T7: whatever reached a `CatalogBuild`, a status name is text and
    /// only an https link leaves the API; a refusal of the forge says so.
    #[test]
    fn a_build_tab_passes_text_and_https_links_only() {
        let mut b = CatalogBuild::new(
            "component.weebodevimage",
            catalog_api::CatalogBuildSpec {
                target: catalog_api::TabTarget {
                    kind: TargetKind::Component,
                    namespace: "team-weebo".into(),
                    name: "weebodevimage".into(),
                },
            },
        );
        b.status = Some(catalog_api::CatalogBuildStatus {
            statuses: vec![catalog_api::CommitStatus {
                name: "<script>alert(1)</script>".into(),
                state: StatusState::Failure,
                lint: false,
                date: None,
                link: Some("javascript:alert(1)".into()),
            }],
            conditions: vec![Condition {
                type_: reason::FORGE_PERMISSION_MISSING.into(),
                status: "True".into(),
                reason: reason::FORGE_PERMISSION_MISSING.into(),
                message: String::new(),
                last_transition_time: None,
            }],
            ..catalog_api::CatalogBuildStatus::default()
        });
        let p = ProjectBuild::from(&b);
        assert_eq!(p.statuses[0].name, "<script>alert(1)</script>");
        assert_eq!(p.statuses[0].link, None);
        assert_eq!(p.statuses[0].state, BuildState::Failure);
        assert!(p.permission_missing);
    }

    /// RFC 0007 §7.3: namespace and name are DNS names before any relay.
    #[test]
    fn path_parts_are_dns_names() {
        assert!(dns("team-weebo", 63, false));
        assert!(dns("forgejo.batleforc-org.weebo-si", 253, true));
        for bad in ["", "Team", "a/b", "..", "-a", "a.", "a_b", "a%2f"] {
            assert!(!dns(bad, 253, true), "{bad}");
        }
        assert!(!dns("a.b", 63, false));
        assert!(!dns(&"a".repeat(64), 63, false));
    }
}
