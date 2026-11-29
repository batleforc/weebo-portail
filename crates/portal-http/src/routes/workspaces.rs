//! `/api/v1/me/workspaces`: the viewer's Che workspaces (RFC 0009 §4.4).
//! **No route takes a namespace**: it is computed from the token's
//! `preferred_username` (threat T1), and every read goes to the apiserver
//! with the viewer's token through the two reads of
//! [`WorkspaceClient`]. Off (`404`) unless `[features.dashboard]` is on.

use axum::Json;
use axum::extract::{Path, State};
use jiff::Timestamp;
use k8s_openapi::api::core::v1::Event;
use kube::ResourceExt;
use portal_auth::Viewer;
use serde::Serialize;
use utoipa::ToSchema;

use crate::AppState;
use crate::dashboard::{Dashboard, DevWorkspace, Workspace, WorkspaceDetail, recent_events};
use crate::error::{ApiError, ErrorBody};
use crate::relay::WorkspaceClient;
use crate::routes::projects::{dns, refused_or};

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

/// The workspaces and the 50 most recent events of `namespace`, both read
/// with the viewer's token. A refused listing reads as « none ».
async fn read(
    client: &WorkspaceClient,
    namespace: &str,
) -> Result<(Vec<DevWorkspace>, bool, Vec<Event>), ApiError> {
    let (workspaces, events) = tokio::join!(
        client.list_devworkspaces(namespace),
        client.list_events(namespace)
    );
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
    Ok((items, truncated, events))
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
        }));
    };
    let (items, truncated, events) = read(&client(&state, &viewer)?, &namespace).await?;
    let now = Timestamp::now();
    let mut items: Vec<Workspace> = items
        .iter()
        .map(|dw| dash.summary(dw, &namespace, &events, now))
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(WorkspaceList {
        namespace: Some(namespace),
        che_url,
        items,
        truncated,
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
    let (items, _, events) = read(&client(&state, &viewer)?, &namespace).await?;
    let dw = items
        .iter()
        .find(|dw| dw.name_any() == name)
        .ok_or(ApiError::NotFound)?;
    Ok(Json(dash.detail(dw, &namespace, &events, Timestamp::now())))
}
