//! « Mes workspaces » (RFC 0009 phases 1 to 3), without I/O: the
//! workspace namespace of a viewer, the state and the personal checks of a
//! workspace, the diagnostics drawn from its message and events, what its
//! devfile asks for, where its button goes, and (phase 3) its volume's
//! filling and the namespace's quotas from the `WorkspaceUsage` the
//! operator writes. Nothing here is stored:
//! everything is computed per request, for the workspace's owner (§7.2).

use catalog_api::WorkspaceUsageStatus;
use jiff::{SignedDuration, Timestamp};
use k8s_openapi::api::core::v1::Event;
use kube::{CustomResource, ResourceExt};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::config::{ConfigError, DashboardConfig};
use crate::routes::projects::{CheckState, ProjectCheck, dns};

/// The DevWorkspace Operator's kind, read only: the fields the page shows,
/// the rest ignored. Never written by the portal (§6.P.5).
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, Default)]
#[kube(
    group = "workspace.devfile.io",
    version = "v1alpha2",
    kind = "DevWorkspace",
    namespaced,
    status = "DevWorkspaceStatus",
    schema = "disabled"
)]
pub struct DevWorkspaceSpec {
    #[serde(default)]
    pub started: bool,
    /// The flattened devfile: only its attributes and endpoints are read.
    #[serde(default)]
    pub template: serde_json::Value,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DevWorkspaceStatus {
    pub phase: Option<String>,
    pub message: Option<String>,
    pub main_url: Option<String>,
    /// Prefix of the names of its pods and deployment
    /// (`controller.devfile.io/devworkspace_id`).
    pub devworkspace_id: Option<String>,
    #[serde(default)]
    pub conditions: Vec<DevWorkspaceCondition>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DevWorkspaceCondition {
    #[serde(rename = "type")]
    pub kind: String,
    pub last_transition_time: Option<Timestamp>,
}

/// Annotations the hardening writes on a `DevWorkspace` (RFC 0009 [R3]).
pub const CONTRACT: &str = "hardening.weebo.io/devfile-contract";
pub const CONTRACT_REASON: &str = "hardening.weebo.io/devfile-contract-reason";
pub const DWOC_PIN: &str = "hardening.weebo.io/dwoc-pin";
pub const IMAGE_REWRITE: &str = "hardening.weebo.io/image-rewrite";
/// Written by Che's dashboard on a start or a stop.
const CHE_UPDATED: &str = "che.eclipse.org/last-updated-timestamp";
/// Devfile attributes the hardening reads (weebo-si-hardening).
const NETWORK_PROFILES: &str = "hardening.weebo.io/network-profiles";
const TEAM_TOOLS: &str = "hardening.weebo.io/team-tools";
const ENDPOINT_ACCESS: &str = "hardening.weebo.io/access";

/// The events read per page: the most recent of the namespace (§4.2).
pub const EVENTS: usize = 50;
/// The longest list of requested keys shown.
const MAX_KEYS: usize = 32;

/// The diagnostics of phase 1: a name and the literal that recognises it,
/// in the workspace's message or in an event (reason or message). The
/// sentence and the gesture are the page's (RFC 0009 §11, messages file).
const DIAGNOSTICS: &[(&str, &str)] = &[("volume-mount-failed", "FailedMount")];

/// `[features.dashboard]`, checked.
#[derive(Clone, Debug)]
pub struct Dashboard {
    namespace_template: String,
    /// `https://host[:port]`, no trailing `/`.
    che_url: String,
    che_host: String,
    dormant_after: SignedDuration,
    /// `workspace-volume` watches past this filling, in `(0, 1]`.
    volume_watch: f64,
    /// The lines of a clone log read (§4.3: 1 to 1 000).
    log_tail_lines: u32,
    /// RFC 0016: the bricks that host the workspaces and mirror their packages.
    host_brick: Option<String>,
    mirror_brick: Option<String>,
}

/// What the portal knows of a namespace's volumes and quotas (RFC 0009
/// §4.1, §4.3), from its `WorkspaceUsage` and the index's `longhorn` beat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Usage {
    /// No `longhorn` beat: the operator's feature is off. No filling is
    /// shown and `workspace-volume` does not exist.
    Off,
    /// No readable `WorkspaceUsage`, an unreadable index, or a beat older
    /// than an hour: « inconnu ».
    Unknown,
    Known(WorkspaceUsageStatus),
}

impl Usage {
    fn known(&self) -> Option<&WorkspaceUsageStatus> {
        match self {
            Self::Known(u) => Some(u),
            Self::Off | Self::Unknown => None,
        }
    }
}

/// The DevWorkspace Operator's PVC names (`storage-<devworkspaceId>` per
/// workspace, `claim-devworkspace` shared by a namespace's workspaces).
const PER_WORKSPACE_PVC: &str = "storage-";
const COMMON_PVC: &str = "claim-devworkspace";

impl Dashboard {
    /// `None` when the section is absent or `enabled = false`.
    pub fn from_config(config: Option<&DashboardConfig>) -> Result<Option<Self>, ConfigError> {
        let Some(c) = config.filter(|c| c.enabled) else {
            return Ok(None);
        };
        let che_url = c.che_url.trim_end_matches('/').to_owned();
        let che_host = che_url
            .strip_prefix("https://")
            .and_then(|rest| rest.split('/').next())
            .unwrap_or_default()
            .to_owned();
        Ok(Some(Self {
            namespace_template: c.workspace_namespace.clone(),
            che_url,
            che_host,
            dormant_after: c.dormant_after()?,
            volume_watch: c.volume_watch,
            log_tail_lines: c.log_tail_lines,
            host_brick: c.host_brick.clone(),
            mirror_brick: c.mirror_brick.clone(),
        }))
    }

    pub fn host_brick(&self) -> Option<&str> {
        self.host_brick.as_deref()
    }

    pub fn mirror_brick(&self) -> Option<&str> {
        self.mirror_brick.as_deref()
    }

    pub fn log_tail_lines(&self) -> u32 {
        self.log_tail_lines
    }

    pub fn che_url(&self) -> &str {
        &self.che_url
    }

    /// The viewer's workspace namespace, from the token's
    /// `preferred_username`; `None` when it gives no DNS label (§7.3): an
    /// empty block, and no call.
    pub fn namespace_for(&self, username: Option<&str>) -> Option<String> {
        let ns = self.namespace_template.replace("{username}", username?);
        dns(&ns, 63, false).then_some(ns)
    }

    /// Where the button goes (§4.2, threat T8): the IDE when the workspace
    /// runs and its `mainUrl` is on Che's host, else Che's page that
    /// starts it. No other host is ever linked.
    pub fn open_link(&self, dw: &DevWorkspace, namespace: &str) -> OpenLink {
        let status = dw.status.as_ref();
        let ide = status
            .filter(|s| s.phase.as_deref() == Some("Running"))
            .and_then(|s| s.main_url.as_deref())
            .filter(|u| self.on_che(u));
        match ide {
            Some(url) => OpenLink {
                url: url.to_owned(),
                kind: OpenKind::Ide,
            },
            None => OpenLink {
                url: format!(
                    "{}/dashboard/#/ide/{namespace}/{}",
                    self.che_url,
                    dw.name_any()
                ),
                kind: OpenKind::Start,
            },
        }
    }

    fn on_che(&self, url: &str) -> bool {
        url.strip_prefix("https://")
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .is_some_and(|host| host == self.che_host)
    }

    /// One line of the block (`events`: the namespace's, most recent first;
    /// `usage`: the namespace's `WorkspaceUsage`, `None` when unknown).
    pub fn summary(
        &self,
        dw: &DevWorkspace,
        namespace: &str,
        events: &[Event],
        usage: &Usage,
        now: Timestamp,
    ) -> Workspace {
        let status = dw.status.as_ref();
        let phase = status.and_then(|s| s.phase.clone());
        let state = state_of(phase.as_deref());
        let since = since_of(dw);
        let message = status.and_then(|s| s.message.clone());
        let own = events_of(dw, events);
        let volume = volume_of(dw, usage.known());
        let mut checks = vec![
            failed_check(state),
            self.dormant_check(state, since, now),
            contract_check(dw),
        ];
        if *usage != Usage::Off {
            checks.push(self.volume_check(volume.as_ref()));
        }
        Workspace {
            name: dw.name_any(),
            phase,
            state,
            since: since.map(|t| t.to_string()),
            checks,
            volume,
            diagnostics: diagnostics(message.as_deref(), &own),
            message,
            open: self.open_link(dw, namespace),
            image: image_repo(&dw.spec.template),
            mirror: false,
            repos: workspace_repos(std::slice::from_ref(dw))
                .into_iter()
                .collect(),
        }
    }

    fn dormant_check(
        &self,
        state: WorkspaceState,
        since: Option<Timestamp>,
        now: Timestamp,
    ) -> ProjectCheck {
        let (value, reason, message) = match (state, since) {
            (WorkspaceState::Stopped, None) => (
                CheckState::Unknown,
                "NoDate",
                "stopped, since an unknown date".to_owned(),
            ),
            (WorkspaceState::Stopped, Some(at)) if now.duration_since(at) > self.dormant_after => {
                (CheckState::Watch, "Dormant", format!("stopped since {at}"))
            }
            (WorkspaceState::Stopped, Some(at)) => {
                (CheckState::Ok, "Recent", format!("stopped since {at}"))
            }
            _ => (CheckState::Ok, "NotStopped", String::new()),
        };
        check("workspace-dormant", value, reason, message)
    }

    /// `workspace-volume` (§4.2): to watch past `volume_watch`, unknown
    /// without a reading. The filling is Longhorn's allocated blocks, an
    /// « environ ».
    fn volume_check(&self, volume: Option<&WorkspaceVolume>) -> ProjectCheck {
        let (value, reason, message) = match volume {
            None => (CheckState::Unknown, "NoUsage", String::new()),
            Some(v) if f64::from(v.percent) > self.volume_watch * 100.0 => (
                CheckState::Watch,
                "AlmostFull",
                format!("about {} %", v.percent),
            ),
            Some(v) => (CheckState::Ok, "Room", format!("about {} %", v.percent)),
        };
        check("workspace-volume", value, reason, message)
    }

    /// The detail page: the line, plus what the hardening wrote, what the
    /// devfile asks for, the namespace's quotas, and the workspace's recent
    /// events.
    pub fn detail(
        &self,
        dw: &DevWorkspace,
        namespace: &str,
        events: &[Event],
        usage: &Usage,
        now: Timestamp,
    ) -> WorkspaceDetail {
        let annotations = dw.annotations();
        let note = |key: &str| annotations.get(key).cloned();
        WorkspaceDetail {
            workspace: self.summary(dw, namespace, events, usage, now),
            quota: usage.known().map(|u| {
                u.quota
                    .iter()
                    .map(|q| QuotaLine {
                        resource: q.resource.clone(),
                        used: q.used.clone(),
                        hard: q.hard.clone(),
                    })
                    .collect()
            }),
            namespace: namespace.to_owned(),
            contract_reason: note(CONTRACT_REASON),
            dwoc_pin: note(DWOC_PIN),
            image_rewrite: note(IMAGE_REWRITE),
            requested: requested(&dw.spec.template),
            events: events_of(dw, events)
                .into_iter()
                .map(|e| WorkspaceEvent {
                    kind: e.type_.clone(),
                    reason: e.reason.clone(),
                    message: e.message.clone(),
                    at: event_time(e).map(|t| t.to_string()),
                })
                .collect(),
        }
    }
}

/// A workspace's state, in words on the page.
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceState {
    Running,
    Starting,
    Stopping,
    Stopped,
    Failed,
    Unknown,
}

fn state_of(phase: Option<&str>) -> WorkspaceState {
    match phase {
        Some("Running") => WorkspaceState::Running,
        Some("Starting") => WorkspaceState::Starting,
        Some("Stopping" | "Terminating") => WorkspaceState::Stopping,
        Some("Stopped") => WorkspaceState::Stopped,
        Some("Failed" | "Failing") => WorkspaceState::Failed,
        _ => WorkspaceState::Unknown,
    }
}

#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OpenKind {
    /// The running IDE (`status.mainUrl`, on Che's host).
    Ide,
    /// Che's page that starts the workspace.
    Start,
}

/// The button: always to Che's host (threat T8).
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OpenLink {
    pub url: String,
    pub kind: OpenKind,
}

#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticSource {
    /// The `DevWorkspace`'s message.
    Message,
    /// An event of the namespace about the workspace's pods.
    Event,
}

/// Longest image kept (RFC 0016 T6).
const MAX_IMAGE: usize = 512;

/// The image of the first container of a flattened devfile, without its
/// tag nor its digest: what a project publishes (RFC 0016 §4.2). Text only,
/// bounded, never a link (T6).
pub fn image_repo(template: &serde_json::Value) -> Option<String> {
    let image = template
        .get("components")?
        .as_array()?
        .iter()
        .find_map(|c| c.get("container")?.get("image")?.as_str())?;
    let image = image.split('@').next().unwrap_or(image);
    // A tag follows the last `:` of the last segment, never a port's.
    let (head, last) = image.rsplit_once('/').unwrap_or(("", image));
    let last = last.split(':').next().unwrap_or(last);
    let repo = if head.is_empty() {
        last.to_owned()
    } else {
        format!("{head}/{last}")
    };
    (!repo.is_empty() && repo.len() <= MAX_IMAGE && !repo.contains(char::is_control))
        .then_some(repo)
}

/// A named failure: the page says its sentence **above** `raw`, never in
/// its place (§4.2). It triggers nothing (threat T6).
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    /// `volume-mount-failed`.
    pub name: String,
    pub source: DiagnosticSource,
    /// The text it was recognised in, as the cluster wrote it.
    pub raw: String,
}

/// One workspace of the viewer.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub name: String,
    /// `status.phase` as the operator wrote it.
    pub phase: Option<String>,
    pub state: WorkspaceState,
    /// The last change known (conditions, Che's timestamp), RFC 3339.
    pub since: Option<String>,
    /// The cluster's message, as is (shown to its owner only, threat T10).
    pub message: Option<String>,
    /// `workspace-failed`, `workspace-dormant`, `workspace-contract`, and
    /// `workspace-volume` unless the volumes source is off. Personal: in no
    /// project's health (§4.2).
    pub checks: Vec<ProjectCheck>,
    /// Its volume, from the `WorkspaceUsage`; absent when unknown (no
    /// object, a `longhorn` beat older than an hour, or no PVC of its own).
    pub volume: Option<WorkspaceVolume>,
    pub diagnostics: Vec<Diagnostic>,
    pub open: OpenLink,
    /// RFC 0016 §4.4: the image of its first container, without tag nor
    /// digest (`registry.internal/weebo/weebodevimage`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Its namespace holds the configuration the hardening mounts in every
    /// workspace (`registry-config`): its packages come from the mirror.
    pub mirror: bool,
    /// RFC 0009 §4.2: the repositories it clones, as `host/owner/repo`
    /// (credentials, scheme and `.git` dropped), shown as text: a project
    /// the viewer cannot read in the catalogue is not linked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<String>,
}

/// A workspace's volume (RFC 0009 §6.2): Longhorn's allocated blocks, an
/// « environ » of the filling.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceVolume {
    pub pvc: String,
    /// Bytes.
    pub size: u64,
    /// Rounded to the percent; above 100 with snapshots.
    pub percent: u32,
}

/// One resource of the namespace's quotas, as the apiserver writes it.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaLine {
    /// `requests.storage`, `pods`…
    pub resource: String,
    /// `20Gi`.
    pub used: String,
    /// `100Gi`.
    pub hard: String,
}

/// What the devfile asks for; what was granted is the hardening's to write
/// (H4), not the portal's to guess.
#[derive(Serialize, ToSchema, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Requested {
    pub network_profiles: Vec<String>,
    pub team_tools: Vec<String>,
    /// The access keys of its endpoints.
    pub endpoint_access: Vec<String>,
}

#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEvent {
    /// `Normal`, `Warning`.
    pub kind: Option<String>,
    pub reason: Option<String>,
    pub message: Option<String>,
    pub at: Option<String>,
}

#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDetail {
    pub workspace: Workspace,
    pub namespace: String,
    /// `hardening.weebo.io/devfile-contract-reason`; the verdict is the
    /// `workspace-contract` check.
    pub contract_reason: Option<String>,
    /// `hardening.weebo.io/dwoc-pin`, as written.
    pub dwoc_pin: Option<String>,
    /// `hardening.weebo.io/image-rewrite`, as written.
    pub image_rewrite: Option<String>,
    pub requested: Requested,
    /// The namespace's quotas; absent when unknown or off.
    pub quota: Option<Vec<QuotaLine>>,
    /// The recent events about its pods, most recent first.
    pub events: Vec<WorkspaceEvent>,
}

fn check(name: &str, value: CheckState, reason: &str, message: String) -> ProjectCheck {
    ProjectCheck {
        name: name.to_owned(),
        value,
        reason: reason.to_owned(),
        message,
    }
}

fn failed_check(state: WorkspaceState) -> ProjectCheck {
    if state == WorkspaceState::Failed {
        check(
            "workspace-failed",
            CheckState::Todo,
            "Failed",
            String::new(),
        )
    } else {
        check(
            "workspace-failed",
            CheckState::Ok,
            "NotFailed",
            String::new(),
        )
    }
}

/// The hardening's verdict, never recomputed; « inconnu » until written.
fn contract_check(dw: &DevWorkspace) -> ProjectCheck {
    match dw.annotations().get(CONTRACT).map(String::as_str) {
        Some("outdated") => check(
            "workspace-contract",
            CheckState::Todo,
            "Outdated",
            String::new(),
        ),
        Some("current") => check(
            "workspace-contract",
            CheckState::Ok,
            "Current",
            String::new(),
        ),
        Some(_) => check(
            "workspace-contract",
            CheckState::Unknown,
            "Unknown",
            String::new(),
        ),
        None => check(
            "workspace-contract",
            CheckState::Unknown,
            "NotWritten",
            String::new(),
        ),
    }
}

/// The workspace's own volume: its per-workspace PVC, else the namespace's
/// common one (hypothesis: the DevWorkspace Operator's default names).
fn volume_of(dw: &DevWorkspace, usage: Option<&WorkspaceUsageStatus>) -> Option<WorkspaceVolume> {
    let volumes = &usage?.volumes;
    let id = dw
        .status
        .as_ref()
        .and_then(|s| s.devworkspace_id.as_deref())
        .filter(|id| !id.is_empty());
    let own = id.and_then(|id| {
        volumes
            .iter()
            .find(|v| v.pvc.strip_prefix(PER_WORKSPACE_PVC) == Some(id))
    });
    own.or_else(|| volumes.iter().find(|v| v.pvc == COMMON_PVC))
        .map(|v| WorkspaceVolume {
            pvc: v.pvc.clone(),
            size: v.size,
            percent: v.percent,
        })
}

/// The last change known: the latest condition, or Che's timestamp.
fn since_of(dw: &DevWorkspace) -> Option<Timestamp> {
    let conditions = dw
        .status
        .iter()
        .flat_map(|s| &s.conditions)
        .filter_map(|c| c.last_transition_time);
    let che = dw
        .annotations()
        .get(CHE_UPDATED)
        .and_then(|t| t.parse::<Timestamp>().ok());
    conditions.chain(che).max()
}

fn event_time(e: &Event) -> Option<Timestamp> {
    e.last_timestamp
        .as_ref()
        .map(|t| t.0)
        .or_else(|| e.event_time.as_ref().map(|t| t.0))
        .or_else(|| e.first_timestamp.as_ref().map(|t| t.0))
        .or_else(|| e.metadata.creation_timestamp.as_ref().map(|t| t.0))
}

/// The [`EVENTS`] most recent of a listing, most recent first.
pub fn recent_events(mut events: Vec<Event>) -> Vec<Event> {
    events.sort_by_key(|e| std::cmp::Reverse(event_time(e)));
    events.truncate(EVENTS);
    events
}

/// The events about the workspace's pods and deployment, named after its
/// `devworkspaceId`.
fn events_of<'a>(dw: &DevWorkspace, events: &'a [Event]) -> Vec<&'a Event> {
    let Some(id) = dw
        .status
        .as_ref()
        .and_then(|s| s.devworkspace_id.as_deref())
        .filter(|id| !id.is_empty())
    else {
        return Vec::new();
    };
    let prefix = format!("{id}-");
    events
        .iter()
        .filter(|e| {
            e.involved_object
                .name
                .as_deref()
                .is_some_and(|n| n == id || n.starts_with(&prefix))
        })
        .collect()
}

/// Each known diagnostic once: from the message first, else an event.
fn diagnostics(message: Option<&str>, events: &[&Event]) -> Vec<Diagnostic> {
    DIAGNOSTICS
        .iter()
        .filter_map(|(name, literal)| {
            let from_message = message.filter(|m| m.contains(literal)).map(|m| Diagnostic {
                name: (*name).to_owned(),
                source: DiagnosticSource::Message,
                raw: m.to_owned(),
            });
            from_message.or_else(|| {
                events
                    .iter()
                    .find(|e| {
                        e.reason.as_deref() == Some(*literal)
                            || e.message.as_deref().is_some_and(|m| m.contains(literal))
                    })
                    .map(|e| Diagnostic {
                        name: (*name).to_owned(),
                        source: DiagnosticSource::Event,
                        raw: format!(
                            "{}: {}",
                            e.reason.as_deref().unwrap_or_default(),
                            e.message.as_deref().unwrap_or_default()
                        ),
                    })
            })
        })
        .collect()
}

/// A devfile attribute holding keys: `"a,b"` or `["a", "b"]`.
fn keys(value: Option<&serde_json::Value>) -> Vec<String> {
    let words: Vec<String> = match value {
        Some(serde_json::Value::String(s)) => s.split(',').map(str::to_owned).collect(),
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    words
        .into_iter()
        .map(|w| w.trim().to_owned())
        .filter(|w| !w.is_empty())
        .take(MAX_KEYS)
        .collect()
}

/// What the devfile asks the hardening for (§4.2, « Demandé et appliqué »).
fn requested(template: &serde_json::Value) -> Requested {
    let attributes = template.get("attributes");
    let mut endpoint_access: Vec<String> = template
        .get("components")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.pointer("/container/endpoints")?.as_array())
        .flatten()
        .filter_map(|e| e.pointer("/attributes")?.get(ENDPOINT_ACCESS)?.as_str())
        .map(str::to_owned)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    endpoint_access.truncate(MAX_KEYS);
    Requested {
        network_profiles: keys(attributes.and_then(|a| a.get(NETWORK_PROFILES))),
        team_tools: keys(attributes.and_then(|a| a.get(TEAM_TOOLS))),
        endpoint_access,
    }
}

/// Most repositories read from one workspace's devfile.
const MAX_REPOS: usize = 16;

/// A repository URL as `host/owner/repo`, lower case: scheme, user part,
/// port, `.git` and anything past the repository dropped; `git@host:o/r`
/// too. `None` when it is not one.
pub fn repo_key(url: &str) -> Option<String> {
    let url = url.trim().to_lowercase();
    let rest = url.split_once("://").map_or(url.as_str(), |(_, r)| r);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    let (host, path) = rest.split_once(['/', ':'])?;
    // `host:8443/o/r` is a port; `git@host:o/r` is scp's path.
    let path = match path.split_once('/') {
        Some((port, p))
            if rest.get(host.len()..).is_some_and(|r| r.starts_with(':'))
                && !port.is_empty()
                && port.chars().all(|c| c.is_ascii_digit()) =>
        {
            p
        }
        _ => path,
    };
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?.trim_end_matches(".git");
    (!host.is_empty() && !repo.is_empty()).then(|| format!("{host}/{owner}/{repo}"))
}

/// The repositories the viewer's workspaces clone (`spec.template.projects[].git.remotes`).
pub fn workspace_repos(workspaces: &[DevWorkspace]) -> std::collections::BTreeSet<String> {
    workspaces
        .iter()
        .flat_map(|dw| {
            dw.spec
                .template
                .get("projects")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|p| p.pointer("/git/remotes")?.as_object())
                .flat_map(|r| r.values())
                .filter_map(serde_json::Value::as_str)
                .filter_map(repo_key)
                .take(MAX_REPOS)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A project one of whose confirmed locations is one of `repos`.
pub fn clones_any(c: &catalog_api::Component, repos: &std::collections::BTreeSet<String>) -> bool {
    c.status.iter().flat_map(|s| &s.locations).any(|l| {
        l.confirmed
            && l.url
                .as_deref()
                .and_then(repo_key)
                .is_some_and(|k| repos.contains(&k))
    })
}

#[cfg(test)]
mod tests;
