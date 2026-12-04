//! `/api/v1`: each read is relayed with the caller's token (RFC 0007 §4.4).

use axum::Json;
use axum::extract::{Path, Query, State};
use catalog_api::{
    CatalogIndex, GLOBAL_OWNER, INDEX_NAME, Resource, TargetKind, safe_link, tab_object_name,
};
use jiff::Timestamp;
use kube::ResourceExt;
use portal_auth::Viewer;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::relay::KubeClient;
use crate::routes::projects::{ProjectBuild, ProjectOperations, client, dns, refused_or};
use crate::routes::teams::namespace_of;

/// The signed-in user.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub email: String,
    pub groups: Vec<String>,
    /// When the session ends (the token's expiry), RFC 3339.
    pub expires_at: String,
    /// `[features.dashboard]` is on: the home page is the dashboard.
    pub dashboard: bool,
    /// `[features.self_service]` is on: the Self-service tab, once an offer
    /// is published (RFC 0010 §4.2).
    pub self_service: bool,
    /// RFC 0020 §4.1: the enabled plugins, and their tabs.
    pub plugins: Vec<crate::routes::panels::PluginView>,
}

/// Everything the portal knows about the signed-in user, for the « Mon
/// compte » page: the token's claims, and who the apiserver makes of them.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub email: String,
    /// `preferred_username`; absent when Dex did not send it.
    pub username: Option<String>,
    pub sub: Option<String>,
    /// The token's `groups` claim, as Dex sent it.
    pub groups: Vec<String>,
    /// When the session ends (the token's expiry), RFC 3339.
    pub expires_at: String,
    /// Who the apiserver says this is; absent when it did not answer.
    pub cluster: Option<ClusterIdentity>,
}

/// The identity Kubernetes authorizes: every right is bound to these names.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClusterIdentity {
    pub username: String,
    pub groups: Vec<String>,
}

/// A platform brick of `catalog-public`.
#[derive(Serialize, ToSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Brick {
    /// Where it is (`catalog-public`): the way to its card.
    pub namespace: String,
    pub name: String,
    pub title: String,
    pub owner: String,
    pub sync: Option<String>,
    pub health: Option<String>,
    /// `https://` only (threat T9).
    pub link: Option<String>,
    /// RFC 0016: what it uses, from its Application's annotation, as
    /// written; the browser resolves them like a project's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<crate::routes::projects::ProjectRelation>,
    /// RFC 0017: the commit of its last deployment, and when.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployed_at: Option<String>,
    /// `host/owner/repo` its Application reads: the browser resolves it
    /// against the `repoKeys` of the projects it lists (« Déployée par »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployed_from: Option<String>,
}

/// How fresh the catalog is: the index heartbeat (RFC 0007 §5.4).
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Freshness {
    /// The operator's oldest beat, RFC 3339; absent if never.
    pub updated_at: Option<String>,
    /// Past three resyncs without a beat: show the "stale" banner.
    pub stale: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrickPage {
    pub items: Vec<Brick>,
    /// Pass it back as `continue` for the next page.
    pub next: Option<String>,
    /// On the first page only: later pages do not read the index again.
    pub catalog: Option<Freshness>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// The `next` of the previous page.
    #[serde(rename = "continue")]
    #[param(rename = "continue")]
    pub page: Option<String>,
}

/// Longest `continue` token relayed.
const MAX_CONTINUE: usize = 1024;

impl From<&Resource> for Brick {
    fn from(r: &Resource) -> Self {
        Self {
            namespace: r.namespace().unwrap_or_default(),
            name: r.name_any(),
            title: r.spec.title.clone(),
            owner: r.spec.owner.clone(),
            sync: r.spec.sync.clone(),
            health: r.spec.health.clone(),
            link: r
                .spec
                .link
                .as_deref()
                .and_then(safe_link)
                .map(str::to_owned),
            relations: r
                .spec
                .relations
                .iter()
                .filter_map(crate::routes::projects::ProjectRelation::of)
                .collect(),
            revision: r.spec.revision.clone(),
            deployed_at: r.spec.deployed_at.clone(),
            deployed_from: r.spec.deployed_from.clone(),
        }
    }
}

/// The signed-in user
#[utoipa::path(
    get,
    path = "/me",
    tag = "session",
    responses(
        (status = 200, description = "The signed-in user", body = Me),
        (status = 401, description = "No valid session", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_me(State(state): State<AppState>, viewer: Viewer) -> Result<Json<Me>, ApiError> {
    let expires_at = Timestamp::from_second(viewer.expires_at)
        .map_err(|_| ApiError::Internal)?
        .to_string();
    Ok(Json(Me {
        email: viewer.email,
        groups: viewer.groups,
        expires_at,
        dashboard: state.dashboard.is_some(),
        self_service: state.self_service.is_some(),
        plugins: state.plugins.as_ref().clone(),
    }))
}

/// The signed-in user's identity, in the token and for the apiserver
#[utoipa::path(
    get,
    path = "/me/identity",
    tag = "session",
    responses(
        (status = 200, description = "The token's claims and the apiserver's view of them", body = Identity),
        (status = 401, description = "No valid session", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_identity(
    State(state): State<AppState>,
    viewer: Viewer,
) -> Result<Json<Identity>, ApiError> {
    let expires_at = Timestamp::from_second(viewer.expires_at)
        .map_err(|_| ApiError::Internal)?
        .to_string();
    // The page is for finding out why a read is refused: an apiserver that
    // does not answer leaves `cluster` out instead of failing it.
    let cluster = match client(&state, &viewer)?.whoami().await {
        Ok(user) => Some(ClusterIdentity {
            username: user.username.unwrap_or_default(),
            groups: user.groups.unwrap_or_default(),
        }),
        Err(error) => {
            tracing::info!(%error, "self subject review");
            None
        }
    };
    Ok(Json(Identity {
        email: viewer.email,
        username: viewer.username,
        sub: viewer.sub,
        groups: viewer.groups,
        expires_at,
        cluster,
    }))
}

/// The platform bricks the viewer may read, and the catalog's freshness
#[utoipa::path(
    get,
    path = "/resources",
    tag = "catalog",
    params(PageQuery),
    responses(
        (status = 200, description = "One page of bricks", body = BrickPage),
        (status = 400, description = "Invalid page token", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Absent, or refused by the apiserver", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn list_resources(
    State(state): State<AppState>,
    viewer: Viewer,
    Query(query): Query<PageQuery>,
) -> Result<Json<BrickPage>, ApiError> {
    if query.page.as_ref().is_some_and(|p| p.len() > MAX_CONTINUE) {
        return Err(ApiError::BadRequest);
    }
    let client = KubeClient::for_viewer(state.clients.as_ref(), &viewer).map_err(|e| {
        tracing::warn!(error = %e, "relay client");
        ApiError::Internal
    })?;
    let ns = state.public_namespace.as_str();
    let list = client
        .list_resources(ns, query.page.as_deref())
        .await
        .map_err(|e| ApiError::from_kube(&e))?;
    let catalog = match query.page {
        None => Some(freshness(&client, ns, Timestamp::now()).await),
        Some(_) => None,
    };
    Ok(Json(BrickPage {
        items: list.items.iter().map(Brick::from).collect(),
        next: list.metadata.continue_.filter(|c| !c.is_empty()),
        catalog,
    }))
}

/// A brick's card (RFC 0008 §4.5, correction V7): Déploiement, and its
/// Build when the apiserver lets the viewer read it.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrickDetail {
    pub brick: Brick,
    /// The namespace it was read in.
    pub namespace: String,
    /// The operator's warnings on it (`OwnerNotConfirmed`): their messages.
    pub warnings: Vec<String>,
    /// Owned by `weebo_moderator` (no owner label): a global brick.
    pub global: bool,
    pub build: Option<ProjectBuild>,
    /// Its Exploitation tab (RFC 0008 phase 5), next to its Build.
    pub operations: Option<ProjectOperations>,
}

/// One brick, and its Build tab in its owner's namespace or in the platform namespace, as the viewer may read them
#[utoipa::path(
    get,
    path = "/resources/{namespace}/{name}",
    tag = "catalog",
    params(
        ("namespace" = String, Path, description = "The brick's namespace (catalog-public, catalog-unclaimed)"),
        ("name" = String, Path, description = "The brick's name"),
    ),
    responses(
        (status = 200, description = "The brick", body = BrickDetail),
        (status = 400, description = "Not a namespace or object name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Absent, or refused by the apiserver", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_resource(
    State(state): State<AppState>,
    viewer: Viewer,
    Path((namespace, name)): Path<(String, String)>,
) -> Result<Json<BrickDetail>, ApiError> {
    if !dns(&namespace, 63, false) || !dns(&name, 253, true) {
        return Err(ApiError::BadRequest);
    }
    let client = client(&state, &viewer)?;
    let r = client
        .get_resource(&namespace, &name)
        .await
        .map_err(|e| ApiError::from_kube(&e))?;
    let global = r.spec.owner == GLOBAL_OWNER;
    // Its Build lives with its owner (decision R5): the team's namespace,
    // or the platform's for a global brick. A refusal is no tab.
    let home = if global {
        Some(state.platform_namespace.clone())
    } else {
        dns(&r.spec.owner, 58, false).then(|| namespace_of(&r.spec.owner))
    };
    let mut build = None;
    let mut operations = None;
    if let (Some(home), Some(object)) = (home, tab_object_name(TargetKind::Resource, &name)) {
        match client.get_build(&home, &object).await {
            Ok(b) => build = Some(ProjectBuild::from(&b)),
            Err(e) => refused_or(&e)?,
        }
        match client.get_operations(&home, &object).await {
            Ok(o) => {
                let index = read_index(&client, &state.public_namespace).await;
                operations = Some(
                    ProjectOperations::from(&o).with_sources(index.as_ref(), Timestamp::now()),
                );
            }
            Err(e) => refused_or(&e)?,
        }
    }
    Ok(Json(BrickDetail {
        brick: Brick::from(&r),
        namespace,
        // RFC 0016: the references of its annotation left out, with the rest.
        warnings: r
            .status
            .iter()
            .flat_map(|s| s.conditions.iter().map(|c| c.message.clone()))
            .chain(r.spec.relation_warnings.iter().cloned())
            .collect(),
        global,
        build,
        operations,
    }))
}

/// An index that cannot be read (absent, refused, broken) is a stale one:
/// the banner says the catalog cannot be dated.
pub async fn freshness(client: &KubeClient, ns: &str, now: Timestamp) -> Freshness {
    freshness_of(read_index(client, ns).await.as_ref(), now)
}

/// The `catalog-index` of `ns`, as the viewer may read it.
pub async fn read_index(client: &KubeClient, ns: &str) -> Option<CatalogIndex> {
    match client.get_config_map(ns, INDEX_NAME).await {
        Ok(cm) => CatalogIndex::from_data(&cm.data.unwrap_or_default()).ok(),
        Err(e) => {
            ApiError::from_kube(&e); // logs the refusal; the index is then stale
            None
        }
    }
}

pub fn freshness_of(index: Option<&CatalogIndex>, now: Timestamp) -> Freshness {
    match index {
        Some(index) => Freshness {
            updated_at: index.updated_at().map(|t| t.to_string()),
            stale: index.is_stale(now),
        },
        None => Freshness {
            updated_at: None,
            stale: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use catalog_api::{ResourceSpec, Source};

    use super::*;

    /// RFC 0016: a brick's relations leave as written; a value this portal
    /// does not know (a newer operator's) is left out, never a failure.
    #[test]
    fn a_bricks_relations_leave_as_written() {
        let mut r = Resource::new(
            "che",
            ResourceSpec {
                source: Source::Argocd,
                title: "che".into(),
                owner: "weebo_moderator".into(),
                sync: None,
                health: None,
                link: None,
                relations: Vec::new(),
                relation_warnings: Vec::new(),
                revision: None,
                deployed_at: None,
                deployed_from: None,
            },
        );
        let json = serde_json::to_value(Brick::from(&r)).unwrap();
        assert!(json.get("relations").is_none());
        r.spec.relations = serde_json::from_value(serde_json::json!([
            {"type": "DependsOn", "kind": "Resource", "name": "dex"},
            {"type": "DependsOn", "kind": "System", "name": "x"}
        ]))
        .unwrap();
        let json = serde_json::to_value(Brick::from(&r)).unwrap();
        assert_eq!(
            json["relations"],
            serde_json::json!([{"type": "dependsOn", "kind": "resource", "name": "dex"}])
        );
    }

    /// T9: whatever reached the object, the API only hands out https links.
    #[test]
    fn a_non_https_link_never_leaves_the_api() {
        let mut r = Resource::new(
            "auth",
            ResourceSpec {
                source: Source::Argocd,
                title: "<script>alert(1)</script>".into(),
                owner: "weebo_moderator".into(),
                sync: None,
                health: None,
                link: Some("javascript:alert(1)".into()),
                relations: Vec::new(),
                relation_warnings: Vec::new(),
                revision: None,
                deployed_at: None,
                deployed_from: None,
            },
        );
        assert_eq!(Brick::from(&r).link, None);
        r.spec.link = Some("https://argo.weebo.poc/applications/argocd/auth".into());
        assert!(Brick::from(&r).link.is_some());
        // Text is passed as is: escaping is the UI's job (Vue, no v-html).
        assert_eq!(Brick::from(&r).title, "<script>alert(1)</script>");
    }
}
