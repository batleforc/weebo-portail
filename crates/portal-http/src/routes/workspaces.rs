//! `/api/v1/me/workspaces`: the viewer's Che workspaces (RFC 0009 §4.4).
//! **No route takes a namespace**: it is computed from the token's
//! `preferred_username` (threat T1), and every read goes to the apiserver
//! with the viewer's token through the reads of [`WorkspaceClient`] (and
//! the catalog index, for the `longhorn` beat). Off (`404`) unless
//! `[features.dashboard]` is on.

use std::collections::BTreeSet;
use std::time::Instant;

use axum::Json;
use axum::extract::{Path, State};
use catalog_api::SOURCE_LONGHORN;
use catalog_api::clone_log::{CLONE_CONTAINER, WORKSPACE_ID_LABEL};
use futures::StreamExt;
use jiff::{SignedDuration, Timestamp};
use k8s_openapi::api::core::v1::Event;
use kube::ResourceExt;
use portal_auth::Viewer;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::dashboard::{Dashboard, DevWorkspace, Usage, Workspace, WorkspaceDetail, recent_events};
use crate::error::{ApiError, ErrorBody};
use crate::relay::{LogError, WorkspaceClient};
use crate::routes::api::read_index;
use crate::routes::projects::{
    AlertLevel, AlertView, BuildState, ProjectBuild, ProjectOperations, dns, refused_or,
};
use crate::routes::teams::{TodoProject, build_of, todo_project};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceList {
    /// The namespace read; absent when the token's username gives none
    /// (nothing was read).
    pub namespace: Option<String>,
    /// Che, for the « Ouvrir Che » link of an empty block.
    pub che_url: String,
    /// Empty too when the viewer has no workspace namespace.
    pub items: Vec<Workspace>,
    /// More than one page (100) of workspaces.
    pub truncated: bool,
    /// RFC 0016: the bricks the graph links every workspace to; absent
    /// when not configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_brick: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirror_brick: Option<String>,
}

fn dashboard(state: &AppState) -> Result<&Dashboard, ApiError> {
    state.dashboard.as_deref().ok_or(ApiError::NotFound)
}

fn client(state: &AppState, viewer: &Viewer) -> Result<WorkspaceClient, ApiError> {
    WorkspaceClient::for_viewer(state.clients.as_ref(), viewer).map_err(|e| {
        tracing::warn!(error = %e, "relay client");
        ApiError::Internal
    })
}

/// Past this age the `longhorn` beat dates nothing: the filling is
/// « inconnu » (RFC 0009 §4.3).
const USAGE_MAX_AGE: SignedDuration = SignedDuration::from_hours(1);

/// What one read of a workspace namespace gives.
struct Read {
    items: Vec<DevWorkspace>,
    truncated: bool,
    events: Vec<Event>,
    usage: Usage,
    /// RFC 0016: the hardening's mounted configuration is there.
    mirror: bool,
}

/// The workspaces, the 50 most recent events and the `WorkspaceUsage` of
/// `namespace`, read with the viewer's token, and the catalog index (its
/// `longhorn` beat), also with the viewer's token. A refused listing reads
/// as « none ». No `longhorn` beat: the source is off; a beat older than an
/// hour, an unreadable index, or a refused or absent `WorkspaceUsage`:
/// « unknown ».
async fn read(state: &AppState, viewer: &Viewer, namespace: &str) -> Result<Read, ApiError> {
    let client = client(state, viewer)?;
    let catalog = crate::routes::projects::client(state, viewer)?;
    let (workspaces, events, usage, index, mounted) = tokio::join!(
        client.list_devworkspaces(namespace),
        client.list_events(namespace),
        client.get_usage(namespace),
        read_index(&catalog, &state.public_namespace),
        client.has_mounted_config(namespace)
    );
    // RFC 0016 decision 3: no right, or no answer, is no link; never an error.
    let mirror = mounted.unwrap_or(false);
    let (items, truncated) = match workspaces {
        Ok(list) => {
            let more = list.metadata.continue_.is_some_and(|c| !c.is_empty());
            (list.items, more)
        }
        Err(e) => {
            refused_or(&e)?;
            (Vec::new(), false)
        }
    };
    let events = match events {
        Ok(list) => recent_events(list.items),
        Err(e) => {
            refused_or(&e)?;
            Vec::new()
        }
    };
    let usage = match (index, usage) {
        (Some(i), _) if !i.heartbeat.contains_key(SOURCE_LONGHORN) => Usage::Off,
        (Some(i), Ok(u)) if i.beat_within(SOURCE_LONGHORN, Timestamp::now(), USAGE_MAX_AGE) => {
            Usage::Known(u.status.unwrap_or_default())
        }
        (_, Err(e)) => {
            refused_or(&e)?;
            Usage::Unknown
        }
        _ => Usage::Unknown,
    };
    Ok(Read {
        items,
        truncated,
        events,
        usage,
        mirror,
    })
}

/// The viewer's workspaces, read in their own namespace with their token
#[utoipa::path(
    get,
    path = "/me/workspaces",
    tag = "dashboard",
    responses(
        (status = 200, description = "The viewer's workspaces; empty without a workspace namespace", body = WorkspaceList),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "The dashboard is off", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn list_workspaces(
    State(state): State<AppState>,
    viewer: Viewer,
) -> Result<Json<WorkspaceList>, ApiError> {
    let dash = dashboard(&state)?;
    let che_url = dash.che_url().to_owned();
    let Some(namespace) = dash.namespace_for(viewer.username.as_deref()) else {
        return Ok(Json(WorkspaceList {
            namespace: None,
            che_url,
            items: Vec::new(),
            truncated: false,
            host_brick: dash.host_brick().map(str::to_owned),
            mirror_brick: dash.mirror_brick().map(str::to_owned),
        }));
    };
    let read = read(&state, &viewer, &namespace).await?;
    let now = Timestamp::now();
    let truncated = read.truncated;
    let mut items: Vec<Workspace> = read
        .items
        .iter()
        .map(|dw| {
            let mut w = dash.summary(dw, &namespace, &read.events, &read.usage, now);
            w.mirror = read.mirror;
            w
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(WorkspaceList {
        namespace: Some(namespace),
        che_url,
        items,
        truncated,
        host_brick: dash.host_brick().map(str::to_owned),
        mirror_brick: dash.mirror_brick().map(str::to_owned),
    }))
}

/// One of the viewer's workspaces: state, raw message, diagnostics, what the hardening wrote and what the devfile asks for
#[utoipa::path(
    get,
    path = "/me/workspaces/{name}",
    tag = "dashboard",
    params(("name" = String, Path, description = "The workspace's name, in the viewer's own namespace")),
    responses(
        (status = 200, description = "The workspace", body = WorkspaceDetail),
        (status = 400, description = "Not an object name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Not one of the viewer's workspaces, or the dashboard is off", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_workspace(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(name): Path<String>,
) -> Result<Json<WorkspaceDetail>, ApiError> {
    let dash = dashboard(&state)?;
    if !dns(&name, 253, true) {
        return Err(ApiError::BadRequest);
    }
    let namespace = dash
        .namespace_for(viewer.username.as_deref())
        .ok_or(ApiError::NotFound)?;
    let read = read(&state, &viewer, &namespace).await?;
    let dw = read
        .items
        .iter()
        .find(|dw| dw.name_any() == name)
        .ok_or(ApiError::NotFound)?;
    Ok(Json(dash.detail(
        dw,
        &namespace,
        &read.events,
        &read.usage,
        Timestamp::now(),
    )))
}

/// What « Vérifier le clone » found (RFC 0009 §4.3, §4.5).
#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CloneOutcome {
    /// The end of the log was read: `log`, and `diagnostic` when known.
    Read,
    /// The apiserver refused the viewer the pods or the log.
    Refused,
    /// No pod any more (or not scheduled): no log to read.
    Gone,
    /// Its pod has no clone container: no project to clone.
    NoClone,
}

/// The end of the clone container's log, read with the viewer's token on
/// their click, masked, and forgotten (threats T2, T3). No `Debug`: the
/// log is only ever serialised into this response.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloneCheck {
    pub outcome: CloneOutcome,
    /// The container read: `project-clone`.
    pub container: &'static str,
    /// `clone-volume-full`; absent when nothing known is recognised.
    pub diagnostic: Option<&'static str>,
    /// The last lines (at most 64 KiB), every address's credentials
    /// replaced by `***`. Text, never markup (T6).
    pub log: Option<String>,
}

fn outcome(outcome: CloneOutcome) -> Json<CloneCheck> {
    Json(CloneCheck {
        outcome,
        container: CLONE_CONTAINER,
        diagnostic: None,
        log: None,
    })
}

/// The apiserver's answer to a pods or log read: a refusal and an absent
/// pod are outcomes the page explains (§4.3); the rest is an error.
fn read_failed(e: &kube::Error) -> Result<Json<CloneCheck>, ApiError> {
    match e {
        kube::Error::Api(s) if s.code == 403 => Ok(outcome(CloneOutcome::Refused)),
        // 400: the pod has no node yet, or its container has not started.
        kube::Error::Api(s) if s.code == 404 || s.code == 400 => Ok(outcome(CloneOutcome::Gone)),
        _ => Err(ApiError::from_kube(e)),
    }
}

/// « Vérifier le clone »: the end of the clone container's log, read with the viewer's token, credentials masked, never kept
#[utoipa::path(
    get,
    path = "/me/workspaces/{name}/clone-check",
    tag = "dashboard",
    params(("name" = String, Path, description = "The workspace's name, in the viewer's own namespace")),
    responses(
        (status = 200, description = "What was found; the log is masked and not kept", body = CloneCheck),
        (status = 400, description = "Not an object name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Not one of the viewer's workspaces, or the dashboard is off", body = ErrorBody),
        (status = 429, description = "More than 6 checks in a minute", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn clone_check(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(name): Path<String>,
) -> Result<Json<CloneCheck>, ApiError> {
    let dash = dashboard(&state)?;
    if !dns(&name, 253, true) {
        return Err(ApiError::BadRequest);
    }
    let namespace = dash
        .namespace_for(viewer.username.as_deref())
        .ok_or(ApiError::NotFound)?;
    // Counted before any read: the 7th call reads nothing (T7).
    if !state.clone_limiter.allow(&viewer.email, Instant::now()) {
        return Err(ApiError::TooManyRequests);
    }
    // That a check was asked, never what it read (§10.1, T3).
    tracing::info!("clone check requested");
    let checked = read_clone(&state, &viewer, &namespace, &name, dash).await;
    count_clone_check(&checked);
    checked
}

/// RFC 0009 §10.1 `portal_log_reads_total{status}` and
/// `portal_diagnostics_total{diagnostic}`: closed sets, never a name.
static LOG_READS: std::sync::LazyLock<opentelemetry::metrics::Counter<u64>> =
    std::sync::LazyLock::new(|| {
        opentelemetry::global::meter("portal")
            .u64_counter("weebo_portal_log_reads")
            .with_description("« Vérifier le clone » checks, by outcome")
            .build()
    });
static DIAGNOSTICS: std::sync::LazyLock<opentelemetry::metrics::Counter<u64>> =
    std::sync::LazyLock::new(|| {
        opentelemetry::global::meter("portal")
            .u64_counter("weebo_portal_diagnostics")
            .with_description("Clone logs read, by diagnostic recognised (none: no known pattern)")
            .build()
    });

fn count_clone_check(checked: &Result<Json<CloneCheck>, ApiError>) {
    let status = match checked {
        Ok(c) => match c.outcome {
            CloneOutcome::Read => "read",
            CloneOutcome::Refused => "refused",
            CloneOutcome::Gone => "gone",
            CloneOutcome::NoClone => "no_clone",
        },
        Err(ApiError::NotFound) => "not_found",
        Err(_) => "error",
    };
    LOG_READS.add(1, &[opentelemetry::KeyValue::new("status", status)]);
    if let Ok(c) = checked
        && c.outcome == CloneOutcome::Read
    {
        DIAGNOSTICS.add(
            1,
            &[opentelemetry::KeyValue::new(
                "diagnostic",
                c.diagnostic.unwrap_or("none"),
            )],
        );
    }
}

/// The reads of « Vérifier le clone », once the limiter let it through.
async fn read_clone(
    state: &AppState,
    viewer: &Viewer,
    namespace: &str,
    name: &str,
    dash: &crate::dashboard::Dashboard,
) -> Result<Json<CloneCheck>, ApiError> {
    let client = client(state, viewer)?;
    let workspaces = match client.list_devworkspaces(namespace).await {
        Ok(l) => l.items,
        Err(e) => {
            refused_or(&e)?;
            Vec::new()
        }
    };
    let dw = workspaces
        .iter()
        .find(|dw| dw.name_any() == name)
        .ok_or(ApiError::NotFound)?;
    // The id goes into a label selector: a DNS label, or nothing is read.
    let Some(id) = dw
        .status
        .as_ref()
        .and_then(|s| s.devworkspace_id.as_deref())
        .filter(|id| dns(id, 63, false))
    else {
        return Ok(outcome(CloneOutcome::Gone));
    };
    let pods = match client.list_workspace_pods(namespace, id).await {
        Ok(l) => l.items,
        Err(e) => return read_failed(&e),
    };
    // The selector is the apiserver's; the label is checked again here.
    let Some(pod) = pods
        .iter()
        .filter(|p| p.labels().get(WORKSPACE_ID_LABEL).map(String::as_str) == Some(id))
        .max_by_key(|p| p.creation_timestamp())
    else {
        return Ok(outcome(CloneOutcome::Gone));
    };
    match client
        .tail_init_log(namespace, pod, id, dash.log_tail_lines())
        .await
    {
        Ok(None) => Ok(outcome(CloneOutcome::NoClone)),
        Ok(Some(raw)) => {
            let lines = usize::try_from(dash.log_tail_lines()).unwrap_or(usize::MAX);
            let masked = raw.mask(lines);
            Ok(Json(CloneCheck {
                outcome: CloneOutcome::Read,
                container: CLONE_CONTAINER,
                diagnostic: masked.diagnostic(),
                log: Some(masked.into_text()),
            }))
        }
        Err(LogError::Kube(e)) => read_failed(&e),
        Err(LogError::Read(_)) => {
            tracing::info!("clone log cut short");
            Err(ApiError::Unavailable)
        }
    }
}

/// One failing status on the default branch of a project of the viewer's
/// team (RFC 0009 §4.2, block 3).
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FailingCi {
    pub namespace: String,
    pub name: String,
    /// The status's name (text).
    pub status: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// To the run on the forge, `https://` only.
    pub link: Option<String>,
}

/// Blocks 2 and 3 of the home page (RFC 0009 §4.2, §4.4); block 1 is
/// `/me/workspaces`.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeBlocks {
    /// « À faire sur mes projets »: the checks to do and to watch of the
    /// projects of my team, and of the public ones my workspaces clone.
    pub todo: Vec<TodoProject>,
    /// « CI en échec »; absent when no Build tab could be read at all (the
    /// Build source looks off: the block does not exist).
    pub failing: Option<Vec<FailingCi>>,
    /// The read budget was reached: not everything is shown.
    pub truncated: bool,
    /// RFC 0019 §6.3: the firing alerts of what the viewer reads (never
    /// `info`), and the silent sources.
    pub alerts: HomeAlerts,
}

/// The alerts block of « Ce qui bloque ».
#[derive(Serialize, ToSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct HomeAlerts {
    pub items: Vec<HomeAlert>,
    /// Ids of the sources a condition says silent.
    pub silent: Vec<String>,
    /// Its own read budget was reached.
    pub truncated: bool,
}

/// `project` or `brick`.
#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AlertTargetKind {
    Project,
    Brick,
}

/// One alert of a component the viewer reads the tab of.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HomeAlert {
    /// Where the component's card is: its namespace and name.
    pub namespace: String,
    pub name: String,
    pub kind: AlertTargetKind,
    /// The team of the object's namespace (`team-<team>`); absent for the
    /// platform's (`catalog-platform`).
    pub team: Option<String>,
    pub alert: AlertView,
}

/// Its own budget (RFC 0019 §6.3): the existing blocks keep theirs.
const ALERT_READS: usize = 100;
/// Most alert lines of the block.
const ALERT_LINES: usize = 50;
/// Alert lists read at once.
const ALERT_CONCURRENCY: usize = 8;

/// Most apiserver reads one home page costs.
// shortcut: tries every team namespace of the index, as /components does
// (the token's groups do not name the team); filter first if teams grow.
const HOME_READS: usize = 200;
/// Most lines of blocks 2 and 3.
const HOME_LINES: usize = 50;

/// Blocks « À faire sur mes projets » and « CI en échec », read with the viewer's token
#[utoipa::path(
    get,
    path = "/me/dashboard",
    tag = "dashboard",
    responses(
        (status = 200, description = "Blocks 2 and 3 of the home page", body = HomeBlocks),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "The dashboard is off", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_dashboard(
    State(state): State<AppState>,
    viewer: Viewer,
) -> Result<Json<HomeBlocks>, ApiError> {
    let dash = dashboard(&state)?;
    let catalog = crate::routes::projects::client(&state, &viewer)?;
    let public = state.public_namespace.as_str();
    let mut budget = HOME_READS;
    let mut spend = || {
        let left = budget.checked_sub(1);
        budget = left.unwrap_or(0);
        left.is_some()
    };
    let mut todo = Vec::new();
    let mut failing = Vec::new();
    let mut builds_seen = false;
    let mut truncated = false;
    let mut mine: BTreeSet<(String, String)> = BTreeSet::new();
    // « Mes projets »: the team namespaces the viewer may list (§4.2),
    // nothing stored. A refusal is another team's.
    let teams = read_index(&catalog, public)
        .await
        .map(|i| i.team_namespaces)
        .unwrap_or_default();
    for ns in &teams {
        if !spend() {
            truncated = true;
            break;
        }
        let list = match catalog.list_components(ns).await {
            Ok(l) => l.items,
            Err(e) => {
                refused_or(&e)?;
                continue;
            }
        };
        let builds = if spend() {
            match catalog.list_builds(ns).await {
                Ok(b) => b.items,
                Err(e) => {
                    refused_or(&e)?;
                    Vec::new()
                }
            }
        } else {
            truncated = true;
            Vec::new()
        };
        builds_seen |= !builds.is_empty();
        for c in &list {
            let name = c.name_any();
            mine.insert((ns.clone(), name.clone()));
            let build = build_of(&builds, &name);
            todo.extend(todo_project(c, build, state.show_eol));
            let Some(b) = build.map(ProjectBuild::from) else {
                continue;
            };
            failing.extend(
                b.statuses
                    .iter()
                    .filter(|s| s.state == BuildState::Failure)
                    .map(|s| FailingCi {
                        namespace: ns.clone(),
                        name: name.clone(),
                        status: s.name.clone(),
                        branch: b.branch.clone(),
                        commit: b.commit.clone(),
                        link: s.link.clone(),
                    }),
            );
        }
    }
    // And the public projects whose repository one of my workspaces clones.
    if let Some(ws_ns) = dash.namespace_for(viewer.username.as_deref())
        && spend()
    {
        let workspaces = match client(&state, &viewer)?.list_devworkspaces(&ws_ns).await {
            Ok(l) => l.items,
            Err(e) => {
                refused_or(&e)?;
                Vec::new()
            }
        };
        let repos = crate::dashboard::workspace_repos(&workspaces);
        if !repos.is_empty() {
            match catalog.list_components(public).await {
                Ok(list) => {
                    for c in &list.items {
                        let key = crate::routes::projects::origin(c);
                        if mine.contains(&key) || !crate::dashboard::clones_any(c, &repos) {
                            continue;
                        }
                        mine.insert(key.clone());
                        if let Some(mut p) = todo_project(c, None, state.show_eol) {
                            (p.namespace, p.name) = key;
                            todo.push(p);
                        }
                    }
                }
                Err(e) => refused_or(&e)?,
            }
        }
    }
    let alerts = home_alerts(&catalog, &teams, &state.platform_namespace).await?;
    let first = |p: &TodoProject| p.checks.first().map(|c| c.value);
    todo.sort_by(|a, b| (first(a), &a.name).cmp(&(first(b), &b.name)));
    // A home page, not a report: the team's page has the rest.
    truncated |= todo.len() > HOME_LINES || failing.len() > HOME_LINES;
    todo.truncate(HOME_LINES);
    failing.truncate(HOME_LINES);
    Ok(Json(HomeBlocks {
        todo,
        failing: builds_seen.then_some(failing),
        truncated,
        alerts,
    }))
}

/// After the projects and the builds, with its own budget: the
/// `CatalogOperations` of each team namespace the index lists, then of the
/// platform's, with the viewer's token. A refusal: no alert from there (a
/// team reading a tab by share only has a `get`, never this list).
async fn home_alerts(
    catalog: &crate::relay::KubeClient,
    teams: &[String],
    platform: &str,
) -> Result<HomeAlerts, ApiError> {
    let mut out = HomeAlerts::default();
    let mut silent = BTreeSet::new();
    // Owned: a `&str` borrowed across the stream is not `Send` enough for axum.
    let namespaces: Vec<String> = teams.iter().cloned().chain([platform.to_owned()]).collect();
    out.truncated = namespaces.len() > ALERT_READS;
    // A few lists at once, in order: 100 one after the other made the home slow.
    let lists: Vec<_> = futures::stream::iter(namespaces.into_iter().take(ALERT_READS))
        .map(|ns| async move {
            let list = catalog.list_operations(&ns).await;
            (ns, list)
        })
        .buffered(ALERT_CONCURRENCY)
        .collect()
        .await;
    for (ns, list) in lists {
        let list = match list {
            Ok(l) => l.items,
            Err(e) => {
                refused_or(&e)?;
                continue;
            }
        };
        let team = ns.strip_prefix("team-").map(str::to_owned);
        for o in &list {
            let tab = ProjectOperations::from(o);
            silent.extend(tab.alert_conditions.iter().map(|c| c.source.clone()));
            let kind = match o.spec.target.kind {
                catalog_api::TargetKind::Component => AlertTargetKind::Project,
                catalog_api::TargetKind::Resource => AlertTargetKind::Brick,
            };
            out.items.extend(
                tab.alerts
                    .into_iter()
                    .filter(|a| a.severity != AlertLevel::Info)
                    .map(|alert| HomeAlert {
                        namespace: o.spec.target.namespace.clone(),
                        name: o.spec.target.name.clone(),
                        kind,
                        team: team.clone(),
                        alert,
                    }),
            );
        }
    }
    // As the tab (`domain::alerts::bound`): critical first, then the oldest; then cut.
    let rank = |a: &HomeAlert| match a.alert.severity {
        AlertLevel::Critical => 0,
        AlertLevel::Warning => 1,
        AlertLevel::Unknown | AlertLevel::Info => 2,
    };
    out.items.sort_by(|a, b| {
        (rank(a), &a.alert.since, &a.namespace, &a.name).cmp(&(
            rank(b),
            &b.alert.since,
            &b.namespace,
            &b.name,
        ))
    });
    out.truncated |= out.items.len() > ALERT_LINES;
    out.items.truncate(ALERT_LINES);
    out.silent = silent.into_iter().collect();
    Ok(out)
}
