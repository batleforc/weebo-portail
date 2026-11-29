//! `/api/v1/teams/{team}/todo`: what a team has to do (RFC 0008 §4.2, page
//! « à faire »). The projects of the team's namespace are listed **with
//! the viewer's token**: only its members may list it, so for anyone else
//! the page does not exist (`404`, threat T9 of RFC 0008).

use axum::Json;
use axum::extract::{Path, State};
use catalog_api::{CatalogBuild, Component, TargetKind};
use jiff::Timestamp;
use kube::ResourceExt;
use portal_auth::Viewer;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::routes::api::{Freshness, freshness_of, read_index};
use crate::routes::projects::{CheckState, ProjectCheck, RUNTIME_EOL, client, dns, refused_or};

/// A project with something to do or to watch.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TodoProject {
    pub namespace: String,
    pub name: String,
    pub title: Option<String>,
    /// Its `todo` and `watch` checks, `todo` first.
    pub checks: Vec<ProjectCheck>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamTodo {
    pub team: String,
    /// The projects with a check to do or to watch, those with something
    /// to do first. Empty: nothing to do.
    pub items: Vec<TodoProject>,
    /// The namespace held more than one page (100) of projects.
    pub truncated: bool,
    pub catalog: Freshness,
}

/// The namespace of a team (weebo-si's `catalog-teams` convention).
pub(crate) fn namespace_of(team: &str) -> String {
    format!("team-{team}")
}

/// The Build of project `name` among `builds` of its namespace.
pub(crate) fn build_of<'a>(builds: &'a [CatalogBuild], name: &str) -> Option<&'a CatalogBuild> {
    builds
        .iter()
        .find(|b| b.spec.target.kind == TargetKind::Component && b.spec.target.name == name)
}

/// A ready project's checks to do and to watch, its Build's included
/// (RFC 0008 §4.2), `todo` first; `None` when it has none.
pub(crate) fn todo_project(
    c: &Component,
    build: Option<&CatalogBuild>,
    show_eol: bool,
) -> Option<TodoProject> {
    let status = c
        .status
        .as_ref()
        .filter(|s| s.ready().is_some_and(|r| r.status == "True"))?;
    let build_checks = build
        .and_then(|b| b.status.as_ref())
        .map(|s| s.checks.as_slice())
        .unwrap_or_default();
    let mut checks: Vec<ProjectCheck> = status
        .checks
        .iter()
        .chain(build_checks)
        .map(ProjectCheck::from)
        .filter(|c| matches!(c.value, CheckState::Todo | CheckState::Watch))
        // RFC 0008 §15: endoflife.date's data only once shown.
        .filter(|c| show_eol || c.name != RUNTIME_EOL)
        .collect();
    checks.sort_by(|a, b| (a.value, &a.name).cmp(&(b.value, &b.name)));
    (!checks.is_empty()).then(|| TodoProject {
        namespace: c.namespace().unwrap_or_default(),
        name: c.name_any(),
        title: status.descriptor.as_ref().map(|d| d.title.clone()),
        checks,
    })
}

/// The checks to do and to watch of the team's projects, as the viewer may list them
#[utoipa::path(
    get,
    path = "/teams/{team}/todo",
    tag = "catalog",
    params(("team" = String, Path, description = "The team's name (`weebo`), not its namespace")),
    responses(
        (status = 200, description = "What the team has to do", body = TeamTodo),
        (status = 400, description = "Not a team name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Not a member of the team: the apiserver refused the listing", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn team_todo(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(team): Path<String>,
) -> Result<Json<TeamTodo>, ApiError> {
    // `team-` plus the name is a DNS label: 58 characters at most.
    if !dns(&team, 58, false) {
        return Err(ApiError::BadRequest);
    }
    let client = client(&state, &viewer)?;
    let namespace = namespace_of(&team);
    let list = client
        .list_components(&namespace)
        .await
        .map_err(|e| ApiError::from_kube(&e))?;
    // RFC 0008 §4.4: the Builds of the namespace too, as the viewer may
    // list them; refused, the page has no `ci` (the tab is not theirs).
    let builds = match client.list_builds(&namespace).await {
        Ok(b) => b.items,
        Err(e) => {
            refused_or(&e)?;
            Vec::new()
        }
    };
    let mut items: Vec<TodoProject> = list
        .items
        .iter()
        .filter_map(|c| todo_project(c, build_of(&builds, &c.name_any()), state.show_eol))
        .collect();
    let first = |p: &TodoProject| p.checks.first().map(|c| c.value);
    items.sort_by(|a, b| (first(a), &a.name).cmp(&(first(b), &b.name)));
    let index = read_index(&client, &state.public_namespace).await;
    Ok(Json(TeamTodo {
        team,
        items,
        truncated: list.metadata.continue_.is_some_and(|c| !c.is_empty()),
        catalog: freshness_of(index.as_ref(), Timestamp::now()),
    }))
}
