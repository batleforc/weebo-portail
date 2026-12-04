//! Types of `catalog.weebo.io`, shared by the operator and the portal
//! (RFC 0007 §6.1): the `Resource` CRD and the `catalog-index` ConfigMap.

pub mod clone_log;
pub mod panel;
pub mod self_service;

pub use panel::{CatalogPanel, CatalogPanelSpec, CatalogPanelStatus};
pub use self_service::{SelfServiceOffer, SelfServiceOfferSpec, SelfServiceOfferStatus};

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};
use kube::CustomResource;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const GROUP: &str = "catalog.weebo.io";
/// On an Argo CD `Application`: `public` makes it a brick of `catalog-public`.
pub const LABEL_VISIBILITY: &str = "catalog.weebo.io/visibility";
/// On an Argo CD `Application`: the team that owns the brick.
pub const LABEL_OWNER: &str = "catalog.weebo.io/owner";
/// On what the operator writes: the source it came from (`argocd`).
pub const LABEL_SOURCE: &str = "catalog.weebo.io/source";
pub const LABEL_MANAGED_BY: &str = "app.kubernetes.io/managed-by";
pub const MANAGED_BY: &str = "catalog-operator";
/// Owner of a brick without `catalog.weebo.io/owner` (RFC 0007 §4.2).
pub const GLOBAL_OWNER: &str = "weebo_moderator";
/// The index ConfigMap, in the public namespace (RFC 0007 §5.4).
pub const INDEX_NAME: &str = "catalog-index";

/// A platform brick (RFC 0007 §4.2, §5.5). Written by the operator only, in
/// `catalog-public` (labelled public) or `catalog-unclaimed` (the rest).
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "Resource",
    namespaced,
    status = "ResourceStatus",
    printcolumn = r#"{"name":"Source","type":"string","jsonPath":".spec.source"}"#,
    printcolumn = r#"{"name":"Sync","type":"string","jsonPath":".spec.sync"}"#,
    printcolumn = r#"{"name":"Health","type":"string","jsonPath":".spec.health"}"#,
    printcolumn = r#"{"name":"Owner","type":"string","jsonPath":".spec.owner"}"#
)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSpec {
    /// The source that wrote this brick.
    pub source: Source,
    /// Its name in the source (the Argo CD Application's name).
    #[schemars(length(max = 253))]
    pub title: String,
    /// The owning team, or `weebo_moderator` for a global brick.
    #[schemars(length(max = 253))]
    pub owner: String,
    /// Argo CD `status.sync.status` (`Synced`, `OutOfSync`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub sync: Option<String>,
    /// Argo CD `status.health.status` (`Healthy`, `Degraded`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub health: Option<String>,
    /// Where to look at it (https only, threat T9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub link: Option<String>,
    /// RFC 0016: what the brick uses, from the `catalog.weebo.io/depends-on`
    /// annotation of its Application, as written (resolved by the portal
    /// against what the viewer reads).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub relations: Vec<Relation>,
    /// The references of that annotation left out, each said. In the spec,
    /// which this pass owns alone: the status is the Build pass's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8), inner(length(max = 256)))]
    pub relation_warnings: Vec<String>,
    /// RFC 0017: the commit of its last deployment (`status.history`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^([0-9a-f]{40}|[0-9a-f]{64})$"))]
    pub revision: Option<String>,
    /// `deployedAt` of that deployment (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub deployed_at: Option<String>,
    /// `host/owner/repo` of the source that commit is from (`repo_key`,
    /// never credentials): the portal resolves it against the projects
    /// the viewer lists (threat T7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[a-z0-9._/-]{1,512}$"))]
    pub deployed_from: Option<String>,
}

/// RFC 0016 §4.1: on an Argo CD Application, the bricks and projects it
/// uses, `[<kind>:][<team>/]<name>, …` (`resource` by default).
pub const ANNOTATION_DEPENDS_ON: &str = "catalog.weebo.io/depends-on";

/// What the operator says of a brick beyond its spec (RFC 0008 §4.3): its
/// warnings, `OwnerNotConfirmed` when the repository of a brick labelled
/// for a team does not name that team.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
pub struct ResourceStatus {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub conditions: Vec<Condition>,
}

/// A source of the operator (RFC 0007 §6.2): Argo CD's Applications, and
/// since phase 4 the CRs of weebo-angos, weebo-batlehub and
/// weebo-authentik, which are facets of a project, never bricks.
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Argocd,
    Angos,
    Batlehub,
    Authentik,
}

impl Source {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Argocd => "argocd",
            Self::Angos => "angos",
            Self::Batlehub => "batlehub",
            Self::Authentik => "authentik",
        }
    }
}

/// On a copy or a discovered project: `published` or `discovered`. An object
/// that carries it is never reconciled as a declaration (RFC 0007 §5.5).
pub const LABEL_ORIGIN: &str = "catalog.weebo.io/origin";
pub const ORIGIN_DISCOVERED: &str = "discovered";
/// The public copy of a `Visibility::Public` project, in `catalog-public`,
/// named `<namespace>.<name>` and labelled `catalog.weebo.io/source:
/// <namespace>.<name>` (RFC 0007 §5.5, §6.2).
pub const ORIGIN_PUBLISHED: &str = "published";
/// On a published `Component`: its copy is removed before it may go (RFC
/// 0007 §6.2, correction V4: no owner reference across namespaces).
pub const FINALIZER: &str = "catalog.weebo.io/public-copy";
/// `catalog.weebo.io/source` of what the mirrors source writes.
pub const SOURCE_FORGEJO_CR: &str = "forgejo-cr";
/// On a namespace: the team it belongs to, and the mark of a team namespace
/// (RFC 0007 §4.2, decision O11).
pub const LABEL_TEAM_NAMESPACE: &str = "platform.weebo.io/team";
/// On a workspace namespace (weebo-si-hardening): never a team namespace.
pub const LABEL_WORKSPACE_NAMESPACE: &str = "hardening.weebo.io/workspace-namespace";

/// A project, declared by a team in its namespace (RFC 0007 §4.1, §5.5).
/// The team writes `spec`; the operator writes `status`.
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "Component",
    namespaced,
    status = "ComponentStatus",
    printcolumn = r#"{"name":"Ready","type":"string","jsonPath":".status.conditions[?(@.type==\"Ready\")].status"}"#,
    printcolumn = r#"{"name":"Reason","type":"string","jsonPath":".status.conditions[?(@.type==\"Ready\")].reason"}"#,
    printcolumn = r#"{"name":"Owner","type":"string","jsonPath":".status.team"}"#,
    printcolumn = r#"{"name":"Locations","type":"string","jsonPath":".spec.locations[*].forge"}"#,
    printcolumn = r#"{"name":"Todo","type":"integer","jsonPath":".status.summary.todo"}"#,
    printcolumn = r#"{"name":"Watch","type":"integer","jsonPath":".status.summary.watch"}"#,
    printcolumn = r#"{"name":"Ok","type":"integer","jsonPath":".status.summary.ok"}"#
)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-kubernetes-validations" = [
    {
        "rule": "!has(self.tabs) || self.tabs.all(k, k.matches('^(build|operations|[a-z0-9-]+[.][a-z0-9-]+)$'))",
        "message": "tabs only has the keys build, operations and <plugin>.<tab>"
    },
    {
        "rule": "(has(self.visibility) && self.visibility == 'Public') || !has(self.tabs) || self.tabs.all(k, !has(self.tabs[k].visibility) || self.tabs[k].visibility != 'Public')",
        "message": "a tab is never more open than its project: tabs.*.visibility Public needs visibility Public"
    }
]))]
pub struct ComponentSpec {
    /// Where the project lives; the first one decides (RFC 0007 §4.2).
    #[schemars(length(min = 1, max = 8))]
    pub locations: Vec<LocationRef>,
    /// `Team` (default, closed) or `Public`: a copy in `catalog-public`.
    #[serde(default)]
    pub visibility: Visibility,
    /// Teams that may read this object, by its name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(
        length(max = 16),
        inner(regex(pattern = r"^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$"))
    )]
    pub shared_with: Vec<String>,
    /// Who reads the sensitive tabs (RFC 0008 §4.1): `build`, `operations`
    /// and, RFC 0020 §6.4, a plugin's `<plugin>.<tab>`, nothing else (CEL
    /// above: a free-key map, so a typo is refused, not dropped). Absent:
    /// the owning team alone.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("maxProperties" = 16))]
    pub tabs: BTreeMap<String, TabSpec>,
}

/// The two tabs that are objects of their own (RFC 0008 §4.2, decision R2).
pub const TAB_BUILD: &str = "build";
pub const TAB_OPERATIONS: &str = "operations";

/// The reading of one sensitive tab. Never more open than its project.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TabSpec {
    /// `Team` (default) or `Public` (only on a `Public` project).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    /// Teams that read this tab, by name; each must read the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(
        length(max = 16),
        inner(regex(pattern = r"^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$"))
    )]
    pub shared_with: Vec<String>,
}

/// A forge id of the operator's configuration, and a repository on it.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema)]
pub struct LocationRef {
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]{0,62}$"))]
    pub forge: String,
    /// `owner/repository`; checked again by `Slug::parse` (threat T8).
    #[schemars(regex(
        pattern = r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,99}/[A-Za-z0-9][A-Za-z0-9_.-]{0,99}$"
    ))]
    pub slug: String,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, JsonSchema)]
pub enum Visibility {
    #[default]
    Team,
    Public,
}

/// What the operator writes (RFC 0007 §4.2). Empty but for `conditions`
/// and `team` while the first location is not confirmed.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComponentStatus {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
    /// The team of the namespace (its `platform.weebo.io/team` label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    /// RFC 0018 §4.2: the team's contact, from the annotation
    /// `platform.weebo.io/contact` of its namespace. Text, never a control
    /// or format character; the portal makes a link of it only when it is
    /// `https://`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 256))]
    pub contact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descriptor: Option<Descriptor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locations: Vec<LocationStatus>,
    /// The project in each brick (RFC 0007 §4.2); phase 1 of RFC 0008:
    /// its Argo CD Applications. Bounded (threat T13 of RFC 0008).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub facets: Vec<Facet>,
    /// RFC 0017 §4.2: the facets left out of the 32, and how many of them
    /// are Applications `Ok` and up to date. Absent when none is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facets_omitted: Option<FacetsOmitted>,
    /// Judgements of the tabs written in this object (RFC 0008 §4.2):
    /// Code (`mirror`, `runtime-eol`, `runtime-pinned`), Interfaces,
    /// Déploiement (`argocd`). Never Build's
    /// (threat T1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub checks: Vec<Check>,
    /// The counts of `checks`, for `kubectl get` (RFC 0008 §6.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<CheckSummary>,
    /// Code tab (RFC 0008 phase 2): what `mise.lock`, `mise.toml`, the
    /// `Containerfile` / `Dockerfile` and the `endoflife.date/products`
    /// annotation say, each with its source. Bounded (threat T13).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub technologies: Vec<Technology>,
    /// Interfaces tab (RFC 0008 phase 4, decision R1): one entry per
    /// `kind: API` of the descriptor. Never the definition itself: only
    /// whether it is readable (threat T5). Bounded (threat T13).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub interfaces: Vec<Interface>,
    /// The hosts of the `IngressRoute`s tied to the project by the label
    /// `catalog.weebo.io/component` (threat T12), sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32), inner(length(max = 253)))]
    pub exposed_hosts: Vec<String>,
    /// RFC 0014 §6.1: `dependsOn`, `consumesApis`, `providesApis` of the
    /// first location's descriptor, as written (never resolved: the portal
    /// resolves them against what the viewer reads, threat T1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub relations: Vec<Relation>,
}

/// Most relations in a `Component` (RFC 0014 §4.3).
pub const MAX_RELATIONS: usize = 32;

/// One reference of the descriptor, `[<kind>:][<namespace>/]<name>`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    #[serde(rename = "type")]
    pub type_: RelationType,
    pub kind: RelationKind,
    /// The Backstage namespace, read as the team; absent: the declaring
    /// team (and always for `resource`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Za-z0-9._-]{1,63}$"))]
    pub team: Option<String>,
    #[schemars(regex(pattern = r"^[A-Za-z0-9._-]{1,63}$"))]
    pub name: String,
}

/// The descriptor key a relation comes from. `Unknown`: written by a newer
/// operator, kept readable (RFC 0014 §6.1, « énumérations tolérantes »).
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum RelationType {
    DependsOn,
    ConsumesApi,
    ProvidesApi,
    #[serde(other)]
    Unknown,
}

#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum RelationKind {
    Component,
    Resource,
    Api,
    #[serde(other)]
    Unknown,
}

/// Most interfaces and exposed hosts in a `Component` (RFC 0008 §6.1).
pub const MAX_INTERFACES: usize = 16;
pub const MAX_HOSTS: usize = 32;

/// One `kind: API` of the descriptor (RFC 0008 §4.2, « Interfaces »).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    #[schemars(length(max = 63))]
    pub name: String,
    /// `openapi`, `asyncapi`, `graphql`, `grpc`, or what the team wrote.
    #[serde(rename = "type")]
    #[schemars(length(max = 63))]
    pub type_: String,
    #[schemars(length(max = 63))]
    pub lifecycle: String,
    #[schemars(length(max = 253))]
    pub owner: String,
    /// `$text` relative: the path in the repository it was read at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 200))]
    pub path: Option<String>,
    /// `$text` towards a URL: kept as a link, never downloaded (`https://`
    /// only, threat T4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub link: Option<String>,
    pub spec: SpecState,
}

/// Whether a definition is readable (check `api-spec`).
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum SpecState {
    /// Missing, too large, or without its required keys: « à faire ».
    Unreadable,
    /// Not read: a URL, a path out of the repository, a forge that did not
    /// answer, a type without a rule.
    Unknown,
    Readable,
}

/// Most technologies in a `Component` (RFC 0008 §6.1).
pub const MAX_TECHNOLOGIES: usize = 64;

/// One tool or image of a project, as its repository says it.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Technology {
    /// The mise tool (`rust`, `aqua:jqlang/jq`) or the image (`rust`).
    #[schemars(length(max = 128))]
    pub name: String,
    /// Exact (`mise.lock`), asked (`mise.toml`, `latest`), or the image tag.
    #[schemars(length(max = 64))]
    pub version: String,
    pub source: TechSource,
    /// The endoflife.date product it is judged against (`nodejs`); absent:
    /// listed, not judged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 63))]
    pub product: Option<String>,
    /// What the end-of-life source says of this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Support>,
    /// End of life of its cycle (`YYYY-MM-DD`), when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 10))]
    pub eol_from: Option<String>,
    /// RFC 0014 §6.1: the file it was read from when not at the root
    /// (`ui/package.json`); absent for the root and the annotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 200))]
    pub path: Option<String>,
}

#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum TechSource {
    MiseLock,
    MiseToml,
    Containerfile,
    Dockerfile,
    /// The `endoflife.date/products` annotation of the descriptor.
    Descriptor,
    /// RFC 0014 §6.1: `packageManager` and `engines.node`.
    PackageJson,
    /// Written by a newer operator (RFC 0014 §13): read, never failing the
    /// whole typed list.
    #[serde(other)]
    Unknown,
}

impl TechSource {
    /// The file it was read from, for the messages.
    pub const fn file(self) -> &'static str {
        match self {
            Self::MiseLock => "mise.lock",
            Self::MiseToml => "mise.toml",
            Self::Containerfile => "Containerfile",
            Self::Dockerfile => "Dockerfile",
            Self::Descriptor => "catalog-info.yaml",
            Self::PackageJson => "package.json",
            Self::Unknown => "unknown",
        }
    }
}

/// `Unknown`: no answer from the source, or no cycle for this version.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, JsonSchema)]
pub enum Support {
    Maintained,
    Eol,
    Unknown,
}

/// Most facets and checks in a `Component` (RFC 0008 §6.1, threat T13).
pub const MAX_FACETS: usize = 32;
pub const MAX_CHECKS: usize = 32;
/// On a brick's CR (an Argo CD `Application`): `<namespace>.<name>` of the
/// project it deploys (RFC 0007 §4.2, « Facettes »).
pub const LABEL_COMPONENT: &str = "catalog.weebo.io/component";

/// The state of a project in one brick: an Argo CD Application, or a CR
/// of angos, BatleHub or Authentik (phase 4: `health` is then `Ready`,
/// `Failed` or `Unknown`, from its kit `Ready` condition, and `sync` is
/// absent).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Facet {
    /// The brick's source (`argocd`, `angos`, `batlehub`, `authentik`).
    pub source: Source,
    #[schemars(length(max = 253))]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub sync: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub health: Option<String>,
    /// `https://` only (threat T9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub link: Option<String>,
    /// RFC 0017: the commit of the last deployment (`status.history`),
    /// never `status.sync.revision`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^([0-9a-f]{40}|[0-9a-f]{64})$"))]
    pub revision: Option<String>,
    /// `deployedAt` of that deployment (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub deployed_at: Option<String>,
    /// Where the version comes from: `commit` (path 1), `image` or `chart`
    /// (path 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<DeployVia>,
    /// Up to date, behind, not comparable or unknown: an information,
    /// never a check (RFC 0017 decision 8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<DeployState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_reason: Option<DeployStateReason>,
    /// The ref compared with: the branch (default or `targetRevision`), the
    /// pinned commit or the tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 255))]
    pub tracked_ref: Option<String>,
    /// `trackedRef` is a commit or a tag: compared with the default branch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Built, never called, on the configured forge (threat T5); only when
    /// `Behind`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub compare_url: Option<String>,
    /// RFC 0017 §4.2, path 2: the tag of the repository an image or the
    /// chart of the project runs, and its commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployed: Option<DeployedVersion>,
    /// Path 2: the stable semver tags of the first page above the deployed
    /// one, highest first, 16 at most (`MAX_NEWER_TAGS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(
        length(max = 16),
        inner(regex(pattern = r"^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$"))
    )]
    pub newer_tags: Vec<String>,
    /// Path 2: the Application runs several versions of the project; the
    /// highest is `deployed`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mixed: bool,
}

/// Most `newerTags` kept on a facet (RFC 0017 §4.4).
pub const MAX_NEWER_TAGS: usize = 16;

/// What a path-2 facet runs (RFC 0017 §4.4, `deployed {commit?, tag?}`):
/// path 1 says its commit in `revision`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeployedVersion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$"))]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^([0-9a-f]{40}|[0-9a-f]{64})$"))]
    pub commit: Option<String>,
}

/// Where a facet's version comes from (RFC 0017 §4.2): a commit of the
/// project's repository (path 1), the tag of an image or of the chart of
/// the project (path 2). `Unknown`: written by a newer operator.
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum DeployVia {
    Commit,
    Image,
    Chart,
    #[serde(other)]
    Unknown,
}

/// The state of a deployment (RFC 0017 §4.2). `Unknown`: the forge did not
/// answer this pass (and any value a newer operator writes).
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, JsonSchema,
)]
pub enum DeployState {
    UpToDate,
    Behind,
    NotComparable,
    #[serde(other)]
    Unknown,
}

/// Why a deployment is `NotComparable` (RFC 0017 §4.2, §4.3).
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum DeployStateReason {
    /// No source of the Application reads a confirmed location of the
    /// project, and no image nor chart is named after it.
    NoProjectSource,
    /// More than 4 tracked refs to read for the project this pass.
    TooManyRefs,
    /// `targetRevision` is neither a commit nor a branch name `branch_ok`.
    RefInvalid,
    /// Path 2: an artefact of the project, its tag absent from the first
    /// page of the repository's tags (or that page too large).
    TagNotFound,
    /// Path 2: the project's artefacts carry no semver tag (`latest`…).
    NotSemver,
    /// Path 2: the forge refuses the list of tags (`403`).
    TagsForbidden,
    #[serde(other)]
    Unknown,
}

/// RFC 0017 §4.2: what the choice of the 32 facets left out.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FacetsOmitted {
    pub total: u32,
    /// Among them, the Applications `Synced`/`Healthy` and up to date.
    pub up_to_date: u32,
}

/// Four values: « inconnu » is the absence of an answer, never good
/// (RFC 0008 §4.2).
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum CheckValue {
    Todo,
    Watch,
    Unknown,
    Ok,
}

/// A named judgement: the operator writes the name, the value and the
/// reason; the sentence and the gesture are the portal's (RFC 0008 §4.2).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// `argocd`, ...
    #[schemars(length(max = 64))]
    pub name: String,
    pub value: CheckValue,
    /// A code (`Degraded`, `OutOfSync`, `NoAnswer`, `SyncedHealthy`, ...).
    #[schemars(length(max = 64))]
    pub reason: String,
    /// What it is about, in English (RFC 0007 §11).
    #[schemars(length(max = 1024))]
    pub message: String,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, JsonSchema)]
pub struct CheckSummary {
    pub todo: u32,
    pub watch: u32,
    pub ok: u32,
}

impl CheckSummary {
    /// `None` without any check: nothing to count.
    pub fn of(checks: &[Check]) -> Option<Self> {
        if checks.is_empty() {
            return None;
        }
        let count =
            |v| u32::try_from(checks.iter().filter(|c| c.value == v).count()).unwrap_or(u32::MAX);
        Some(Self {
            todo: count(CheckValue::Todo),
            watch: count(CheckValue::Watch),
            ok: count(CheckValue::Ok),
        })
    }
}

/// The kit's condition shape (weebo-kit-api `Condition`).
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Condition {
    #[serde(rename = "type")]
    pub type_: String,
    /// `True`, `False` or `Unknown`.
    pub status: String,
    pub reason: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_transition_time: Option<String>,
}

pub const READY: &str = "Ready";

impl ComponentStatus {
    pub fn ready(&self) -> Option<&Condition> {
        self.conditions.iter().find(|c| c.type_ == READY)
    }
}

/// What the `catalog-info.yaml` says (only `kind: Component` is read).
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Descriptor {
    pub title: String,
    /// `metadata.name` (RFC 0014 decision 8): a reference names a project
    /// by it or by the object's name. Absent when not a Backstage name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[A-Za-z0-9._-]{1,63}$"))]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// `https://` only (threat T9).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct Link {
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// One location as read on its forge. Nothing but `forge`, `slug` and
/// `confirmed: false` for a location that is not confirmed (threat T5).
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LocationStatus {
    pub forge: String,
    pub slug: String,
    pub confirmed: bool,
    /// `public` or `private`, as the forge says (GitLab's `internal` is
    /// `private`: closed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// The repository's page on its forge (`https://` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// `forge:owner/repo` this location mirrors (a `ForgejoRepository`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 256))]
    pub mirror_of: Option<String>,
    /// `forge:owner/repo` whose head commit this one is not at: its mirror
    /// source, else the first location (RFC 0007 §4.2, check `mirror`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 256))]
    pub behind: Option<String>,
}

/// The reasons of RFC 0007 §4.3. Warnings are conditions of their own,
/// `Ready` stays true.
pub mod reason {
    pub const READY: &str = "Ready";
    pub const OWNER_NOT_CONFIRMED: &str = "OwnerNotConfirmed";
    pub const LOCATION_NOT_ALLOWED: &str = "LocationNotAllowed";
    pub const NOT_A_TEAM_NAMESPACE: &str = "NotATeamNamespace";
    pub const DESCRIPTOR_INVALID: &str = "DescriptorInvalid";
    pub const FORGE_UNREACHABLE: &str = "ForgeUnreachable";
    pub const UNKNOWN_TEAM: &str = "UnknownTeam";
    pub const LOCATION_NOT_CONFIRMED: &str = "LocationNotConfirmed";
    /// RFC 0008 §4.3: a `mise.*` or `Containerfile` unreadable or too big.
    pub const FILE_UNREADABLE: &str = "FileUnreadable";
    /// RFC 0008 §4.3: `tabs.x.sharedWith` names a team that cannot read the
    /// project; no right is created for it.
    pub const TAB_WIDER_THAN_PROJECT: &str = "TabWiderThanProject";
    /// RFC 0008 §4.3: the forge refused the statuses (`403`, not a quota).
    pub const FORGE_PERMISSION_MISSING: &str = "ForgePermissionMissing";
    /// RFC 0008 §4.3: a `kind: API` document is invalid; no entry for it.
    pub const INTERFACE_INVALID: &str = "InterfaceInvalid";
    /// RFC 0014 §4.3: a relation key or element is malformed; dropped.
    pub const RELATION_INVALID: &str = "RelationInvalid";
    /// RFC 0014 §4.3: more than 32 relations; the first 32 kept.
    pub const RELATIONS_TRUNCATED: &str = "RelationsTruncated";
    /// RFC 0014 §4.3: the tree is too large to list; root files only.
    pub const TREE_TRUNCATED: &str = "TreeTruncated";
    /// RFC 0014 §4.3: more than 16 candidate files; the closest read.
    pub const TECH_FILES_TRUNCATED: &str = "TechFilesTruncated";
    /// RFC 0017 §4.3: a `CHANGELOG.md` too large, binary or not UTF-8;
    /// in `CatalogOperations.status.changeConditions`.
    pub const CHANGELOG_UNREADABLE: &str = "ChangelogUnreadable";
}

/// The Build tab of a project or a brick (RFC 0008 §4.2, §6.1): the
/// statuses of the head commit of the default branch, and the `ci` and
/// `lint` checks, which are written here and nowhere else (threat T1).
/// Named `component.<name>` / `resource.<name>`; a public copy
/// `component.<namespace>.<name>`.
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "CatalogBuild",
    namespaced,
    status = "CatalogBuildStatus",
    printcolumn = r#"{"name":"Head","type":"string","jsonPath":".status.head.commit"}"#,
    printcolumn = r#"{"name":"Failed","type":"integer","jsonPath":".status.failed"}"#,
    printcolumn = r#"{"name":"Pending","type":"integer","jsonPath":".status.pending"}"#
)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBuildSpec {
    pub target: TabTarget,
}

/// The object a tab belongs to.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema)]
pub struct TabTarget {
    pub kind: TargetKind,
    #[schemars(length(max = 63))]
    pub namespace: String,
    #[schemars(length(max = 253))]
    pub name: String,
}

#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum TargetKind {
    Component,
    Resource,
}

impl TargetKind {
    /// The prefix of the tab objects' names.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Component => "component",
            Self::Resource => "resource",
        }
    }
}

/// The Exploitation tab of a project or a brick (RFC 0008 phase 5, §6.1):
/// a link to its supervision (ClickStack), built from the operator's
/// `dashboard_url`; nothing is called. An object of its own so the right to
/// read it is given apart (`tabs.operations`). Named like a `CatalogBuild`.
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "CatalogOperations",
    plural = "catalogoperations",
    namespaced,
    status = "CatalogOperationsStatus"
)]
#[serde(rename_all = "camelCase")]
pub struct CatalogOperationsSpec {
    pub target: TabTarget,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogOperationsStatus {
    /// `https://` only, `{component}` encoded (RFC 0008 §7.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub dashboard_url: Option<String>,
    /// RFC 0018 §6.1: the links of the tab, in the configuration's order,
    /// each built from a template and never called. `dashboard_url` is the
    /// first of them during the 0.8 series.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub links: Vec<OperationsLink>,
    /// RFC 0019 §6.2: the firing alerts of the component, critical first
    /// then the oldest; never in a public copy (T11).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub alerts: Vec<Alert>,
    /// Alerts past the 16 kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub alerts_truncated: u32,
    /// Alerts of this namespace attached to no component: their count only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub alerts_unmatched: u32,
    /// `AlertSourceUnreachable`, one per silent source: since when, and a
    /// short cause, never a URL nor a body (T10).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub alert_conditions: Vec<Condition>,
    /// RFC 0017 §4.4: what changed, per deployed commit of the kept
    /// facets (4 at most), read from `CHANGELOG.md` or the forge's release.
    /// In a public copy only when its location was read public this pass.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 4))]
    pub changes: Vec<Change>,
    /// `ChangelogUnreadable`: a `CHANGELOG.md` too large, binary or not
    /// UTF-8; never in a public copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub change_conditions: Vec<Condition>,
}

/// Most `changes` of a `CatalogOperations` (RFC 0017 §4.2, threat T4).
pub const MAX_CHANGES: usize = 4;
/// Most pending sections of one change (§4.2).
pub const MAX_PENDING: usize = 5;
/// A section's title, in characters (§4.2).
pub const MAX_SECTION_TITLE: usize = 128;
/// A section's body, in bytes: 4 KiB in RFC 0017 §4.2, halved by its
/// §10.3 (the measured `CatalogOperations` passed 64 KiB with 4 KiB).
pub const MAX_SECTION_BODY: usize = 2048;

/// What one deployed commit brought (RFC 0017 §4.4): the Applications that
/// run it, where the text was read, the deployed section and those still
/// pending. Text only, cleaned (threat T1).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    #[schemars(length(min = 1, max = 32), inner(length(max = 253)))]
    pub applications: Vec<String>,
    /// Absent: no `CHANGELOG.md` at the commit, and no release of its tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ChangeSource>,
    /// `commit` (path 1: the deployed section is said « contient »),
    /// `image` or `chart` (path 2).
    pub via: DeployVia,
    /// The deployed commit.
    #[schemars(regex(pattern = r"^([0-9a-f]{40}|[0-9a-f]{64})$"))]
    pub commit: String,
    /// The ref compared with, as on the facet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 255))]
    pub tracked_ref: Option<String>,
    /// From the deployed version to `trackedRef`, on the configured forge,
    /// built and never called; kept even when nothing is pending (path 1:
    /// unpublished commits may wait).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub compare_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployed: Option<ChangeSection>,
    /// The sections at the head of `trackedRef` absent at the deployed
    /// commit, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 5))]
    pub pending: Vec<ChangeSection>,
    /// More than 5 were pending.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending_truncated: bool,
}

/// One section of a changelog: its level-2 title and its body, text.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct ChangeSection {
    #[schemars(length(max = 128))]
    pub title: String,
    #[schemars(length(max = 2048))]
    pub body: String,
}

/// Where a change was read (RFC 0017 decision 4). `Unknown`: written by a
/// newer operator.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChangeSource {
    /// `CHANGELOG.md` at the root (decision 11).
    Changelog,
    /// The body of the forge's release of the deployed tag (path 2).
    Release,
    #[serde(other)]
    Unknown,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if hands a reference"
)]
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The beat of an alert source in the index: `alerts:<id>` (RFC 0019
/// decision 10). Not the catalog's freshness: it never raises the banner.
pub const BEAT_ALERTS_PREFIX: &str = "alerts:";

/// `critical`, `warning`, `info`, or `unknown` (any other value).
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum AlertSeverity {
    Critical,
    Warning,
    Info,
    #[default]
    #[serde(other)]
    Unknown,
}

/// One firing alert of a component (RFC 0019 §6.2): text, bounded; its link
/// `https://` on one of its source's `link_hosts` (T6).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    /// The source's `id`.
    #[schemars(length(max = 31))]
    pub source: String,
    #[schemars(length(max = 128))]
    pub name: String,
    pub severity: AlertSeverity,
    /// The source's start, or first seen (Gatus, Uptime Kuma).
    #[schemars(length(max = 64))]
    pub since: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 256))]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub link: Option<String>,
    /// Kept from before while its source does not answer (24 h at most).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stale: bool,
}

/// Most links of a `CatalogOperations` (RFC 0018 §4.2, threat T3).
pub const MAX_OPERATIONS_LINKS: usize = 8;

/// One link of the Exploitation tab (RFC 0018 §6.1): its title is the
/// operator's configuration, its URL `https://` on a fixed host.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct OperationsLink {
    #[schemars(length(min = 1, max = 40))]
    pub title: String,
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub url: String,
}

/// Most statuses kept in a `CatalogBuild` (RFC 0008 §6.1).
pub const MAX_STATUSES: usize = 64;

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBuildStatus {
    /// Warnings: `ForgePermissionMissing`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<BuildHead>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub statuses: Vec<CommitStatus>,
    /// `ci` and `lint` (RFC 0008 §4.2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub checks: Vec<Check>,
    /// Statuses in failure and pending, for `kubectl get`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<u32>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct BuildHead {
    #[schemars(length(max = 255))]
    pub branch: String,
    #[schemars(length(max = 64))]
    pub commit: String,
}

/// One status of the head commit, normalised (RFC 0008 §5.3). Its name is
/// text, never interpreted; its link leads to the forge's host only
/// (threat T7).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommitStatus {
    #[schemars(length(max = 128))]
    pub name: String,
    pub state: StatusState,
    /// Its name holds a word of `lint_contexts`.
    #[serde(default)]
    pub lint: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub link: Option<String>,
}

#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, JsonSchema,
)]
pub enum StatusState {
    Failure,
    Pending,
    Other,
    Success,
}

/// The name of the tab object of `kind` `name` in its own namespace
/// (`component.app-a`); `None` past 253 characters (no tab, closed).
pub fn tab_object_name(kind: TargetKind, name: &str) -> Option<String> {
    let n = format!("{}.{name}", kind.prefix());
    (n.len() <= 253).then_some(n)
}

/// `https://` links only: anything else (`javascript:`, `data:`, relative)
/// is dropped (threat T9). The portal applies it again before answering.
pub fn safe_link(link: &str) -> Option<&str> {
    link.strip_prefix("https://")
        .filter(|rest| !rest.is_empty() && !rest.starts_with('/'))
        .map(|_| link)
}

/// The one `WorkspaceUsage` of a workspace namespace (RFC 0009 §6.2).
pub const USAGE_NAME: &str = "usage";
/// The heartbeat key of the volumes and quotas source (RFC 0009 §4.3).
pub const SOURCE_LONGHORN: &str = "longhorn";
/// Most volumes and quota lines kept in a `WorkspaceUsage`.
pub const MAX_USAGE_LINES: usize = 32;

/// What a workspace namespace's owner cannot read themselves (RFC 0009
/// §5.2): the filling of its Longhorn volumes and its quotas. Written by
/// the operator, named `usage`, read with the owner's token through the
/// `RoleBinding` weebo-si's `user-app` lays (decision V1). Its reading
/// time is the `longhorn` beat of the index, not a field: it is rewritten
/// only when it changes (V4).
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "WorkspaceUsage",
    namespaced,
    status = "WorkspaceUsageStatus"
)]
pub struct WorkspaceUsageSpec {}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
pub struct WorkspaceUsageStatus {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub volumes: Vec<VolumeUsage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub quota: Vec<QuotaUsage>,
}

/// One Longhorn volume bound to a PVC of the namespace. Its filling is
/// Longhorn's allocated blocks, not the file system's free space: the page
/// says « environ » (RFC 0009 §4.2). Only the rounded percent is kept: the
/// allocated bytes move at every write, and would rewrite the object at
/// every pass (V4).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct VolumeUsage {
    #[schemars(length(max = 253))]
    pub pvc: String,
    /// Bytes.
    pub size: u64,
    /// Allocated bytes over `size`, rounded to the percent (above 100 with snapshots).
    pub percent: u32,
}

/// One resource of a `ResourceQuota` of the namespace, its quantities as
/// the apiserver writes them (`20Gi`, `100Gi`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct QuotaUsage {
    #[schemars(length(max = 253))]
    pub resource: String,
    #[schemars(length(max = 64))]
    pub used: String,
    #[schemars(length(max = 64))]
    pub hard: String,
}

/// The `catalog-index` ConfigMap (RFC 0007 §5.4): the team namespaces and
/// the heartbeat, one timestamp per source, written at every pass whether
/// anything changed or not. It is the only periodic write of the catalog.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CatalogIndex {
    pub team_namespaces: Vec<String>,
    pub heartbeat: BTreeMap<String, Timestamp>,
    pub resync_seconds: u64,
}

const KEY_TEAMS: &str = "teamNamespaces";
const KEY_HEARTBEAT: &str = "heartbeat";
const KEY_RESYNC: &str = "resyncSeconds";
/// The banner shows past this many resyncs without a beat (RFC 0007 §4.5).
pub const STALE_AFTER_RESYNCS: i64 = 3;

#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("catalog-index: missing key {0}")]
    Missing(&'static str),
    #[error("catalog-index: key {key}: {source}")]
    Json {
        key: &'static str,
        source: serde_json::Error,
    },
    #[error("catalog-index: resyncSeconds is not a number")]
    Resync,
}

impl CatalogIndex {
    pub fn to_data(&self) -> Result<BTreeMap<String, String>, IndexError> {
        let teams =
            serde_json::to_string(&self.team_namespaces).map_err(|source| IndexError::Json {
                key: KEY_TEAMS,
                source,
            })?;
        let heartbeat =
            serde_json::to_string(&self.heartbeat).map_err(|source| IndexError::Json {
                key: KEY_HEARTBEAT,
                source,
            })?;
        Ok(BTreeMap::from([
            (KEY_TEAMS.to_owned(), teams),
            (KEY_HEARTBEAT.to_owned(), heartbeat),
            (KEY_RESYNC.to_owned(), self.resync_seconds.to_string()),
        ]))
    }

    pub fn from_data(data: &BTreeMap<String, String>) -> Result<Self, IndexError> {
        let get = |key| data.get(key).ok_or(IndexError::Missing(key));
        Ok(Self {
            team_namespaces: serde_json::from_str(get(KEY_TEAMS)?).map_err(|source| {
                IndexError::Json {
                    key: KEY_TEAMS,
                    source,
                }
            })?,
            heartbeat: serde_json::from_str(get(KEY_HEARTBEAT)?).map_err(|source| {
                IndexError::Json {
                    key: KEY_HEARTBEAT,
                    source,
                }
            })?,
            resync_seconds: get(KEY_RESYNC)?.parse().map_err(|_| IndexError::Resync)?,
        })
    }

    /// The oldest beat of the catalog's sources: what "updated at"
    /// honestly means when one source lags. `None` when no source ever
    /// beat. The `longhorn` beat dates the `WorkspaceUsage`s, not the
    /// catalog: a stalled Longhorn says « inconnu » on a volume, it raises
    /// no banner (RFC 0009 §10.2).
    pub fn updated_at(&self) -> Option<Timestamp> {
        self.heartbeat
            .iter()
            .filter(|(k, _)| k.as_str() != SOURCE_LONGHORN && !k.starts_with(BEAT_ALERTS_PREFIX))
            .map(|(_, at)| *at)
            .min()
    }

    /// `source` beat less than `max` ago (RFC 0009 §4.3: `longhorn`, one hour).
    pub fn beat_within(&self, source: &str, now: Timestamp, max: SignedDuration) -> bool {
        self.heartbeat
            .get(source)
            .is_some_and(|at| now.duration_since(*at) <= max)
    }

    /// True when the oldest beat is older than three resyncs, or absent: a
    /// quiet hour and a stopped operator no longer look alike.
    pub fn is_stale(&self, now: Timestamp) -> bool {
        let Some(at) = self.updated_at() else {
            return true;
        };
        let resync = i64::try_from(self.resync_seconds).unwrap_or(i64::MAX);
        let limit = SignedDuration::from_secs(resync.saturating_mul(STALE_AFTER_RESYNCS));
        now.duration_since(at) > limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn index(beats: &[(&str, &str)]) -> CatalogIndex {
        CatalogIndex {
            team_namespaces: vec!["team-weebo".into()],
            heartbeat: beats.iter().map(|(k, v)| ((*k).into(), at(v))).collect(),
            resync_seconds: 600,
        }
    }

    #[test]
    fn the_index_round_trips_through_configmap_data() {
        let index = index(&[("argocd", "2026-11-29T21:58:00Z")]);
        let data = index.to_data().unwrap();
        assert_eq!(CatalogIndex::from_data(&data).unwrap(), index);
    }

    #[test]
    fn a_broken_index_is_an_error_not_a_default() {
        let mut data = index(&[]).to_data().unwrap();
        data.insert("heartbeat".into(), "{not json".into());
        assert!(CatalogIndex::from_data(&data).is_err());
        data.remove("heartbeat");
        assert!(matches!(
            CatalogIndex::from_data(&data),
            Err(IndexError::Missing("heartbeat"))
        ));
    }

    /// §6.P.13: past three resyncs (30 min by default) the banner shows.
    #[test]
    fn stale_after_three_resyncs_or_without_any_beat() {
        let index = index(&[("argocd", "2026-11-29T21:10:00Z")]);
        assert!(!index.is_stale(at("2026-11-29T21:40:00Z")));
        assert!(index.is_stale(at("2026-11-29T21:40:01Z")));
        assert!(CatalogIndex::default().is_stale(at("2026-11-29T21:40:00Z")));
    }

    #[test]
    fn the_oldest_source_dates_the_catalog() {
        let index = index(&[
            ("argocd", "2026-11-29T21:50:00Z"),
            ("forgejo", "2026-11-29T21:10:00Z"),
        ]);
        assert_eq!(index.updated_at(), Some(at("2026-11-29T21:10:00Z")));
    }

    /// RFC 0009 §4.3, §10.2: the `longhorn` beat dates the volumes only.
    #[test]
    fn the_longhorn_beat_dates_the_volumes_not_the_catalog() {
        let index = index(&[
            ("argocd", "2026-11-29T21:50:00Z"),
            ("longhorn", "2026-11-29T20:00:00Z"),
        ]);
        assert_eq!(index.updated_at(), Some(at("2026-11-29T21:50:00Z")));
        let hour = SignedDuration::from_hours(1);
        assert!(index.beat_within("longhorn", at("2026-11-29T21:00:00Z"), hour));
        assert!(!index.beat_within("longhorn", at("2026-11-29T21:00:01Z"), hour));
        assert!(!index.beat_within("forgejo", at("2026-11-29T21:00:00Z"), hour));
    }

    /// RFC 0019 decision 10: an alert source never dates the catalog.
    #[test]
    fn the_alert_beats_never_date_the_catalog() {
        let index = index(&[
            ("argocd", "2026-11-29T21:50:00Z"),
            ("alerts:am", "2026-11-29T10:00:00Z"),
        ]);
        assert_eq!(index.updated_at(), Some(at("2026-11-29T21:50:00Z")));
    }

    /// T9: only https links survive.
    #[test]
    fn only_https_links_are_kept() {
        assert_eq!(
            safe_link("https://argo.weebo.poc/x"),
            Some("https://argo.weebo.poc/x")
        );
        for bad in [
            "javascript:alert(1)",
            "http://x",
            "https://",
            "https:///x",
            "//x",
            "data:text/html,x",
        ] {
            assert_eq!(safe_link(bad), None, "{bad}");
        }
    }
}
