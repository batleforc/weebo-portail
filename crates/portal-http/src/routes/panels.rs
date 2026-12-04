//! RFC 0020 §6.4: the plugins' tabs. `[plugins.<id>]` turns a plugin of
//! the registry on for the portal; `/me` lists them, and a tab's
//! `CatalogPanel` is read with the person's token, like the Build tab.
//! Blocks only, never HTML (T4): the links leave as `https://` or not at all.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, State};
use catalog_api::panel::{BlockKind, CatalogPanel, PanelBlock};
use catalog_api::safe_link;
use catalog_plugins::TabOn;
use portal_auth::Viewer;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::relay::KubeClient;
use crate::routes::projects::{client, dns, refused_or};

/// `[plugins.<id>]` in the portal's TOML: only whether it is on, the
/// plugin's keys being the operator's.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginOn {
    #[serde(default = "on")]
    pub enabled: bool,
}

const fn on() -> bool {
    true
}

/// An enabled plugin, as the interface needs it.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
pub struct PluginView {
    pub id: String,
    pub title: String,
    /// Its tabs on a project's card.
    pub tabs: Vec<PluginTab>,
}

#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
pub struct PluginTab {
    pub id: String,
    pub title: String,
}

/// The plugins `[plugins.*]` turns on, from the registry's manifests. An
/// id the registry does not know stops the start.
pub fn enabled_plugins(config: &BTreeMap<String, PluginOn>) -> Result<Vec<PluginView>, String> {
    let manifests =
        catalog_plugins::manifests(catalog_plugins::PLUGINS).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (id, on) in config {
        let m = manifests
            .iter()
            .find(|m| &m.id == id)
            .ok_or_else(|| format!("plugins.{id}: no such plugin in this portail"))?;
        if !on.enabled {
            continue;
        }
        out.push(PluginView {
            id: m.id.clone(),
            title: m.title.clone(),
            tabs: m
                .provides
                .tabs
                .iter()
                .filter(|t| t.on == TabOn::Component)
                .map(|t| PluginTab {
                    id: t.id.clone(),
                    title: t.title.clone(),
                })
                .collect(),
        });
    }
    Ok(out)
}

/// A plugin's tab of a project.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelView {
    pub blocks: Vec<BlockView>,
    /// When the source was read (RFC 3339).
    pub observed_at: Option<String>,
    pub source: Option<String>,
    /// The last pass failed: why, the blocks being the last ones read.
    pub error: Option<String>,
}

/// One block (RFC 0020 §4.2): `type` says which fields count.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
pub struct BlockView {
    #[serde(rename = "type")]
    pub kind: BlockType,
    pub title: Option<String>,
    /// `text`: plain text.
    pub body: Option<String>,
    /// `facts` (label, value, unit) or `links` (label, url).
    pub items: Vec<ItemView>,
    /// `table`.
    pub columns: Vec<String>,
    pub rows: Vec<Vec<CellView>>,
    /// `checks`: names of the project's checks to show.
    pub checks: Vec<String>,
}

#[derive(Serialize, ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BlockType {
    Text,
    Facts,
    Links,
    Table,
    Checks,
    Stamp,
}

#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
pub struct ItemView {
    pub label: String,
    pub value: Option<String>,
    pub unit: Option<String>,
    /// `https://` only.
    pub url: Option<String>,
}

#[derive(Serialize, ToSchema, Clone, Debug, PartialEq, Eq)]
pub struct CellView {
    pub text: String,
    /// `https://` only.
    pub url: Option<String>,
}

fn link(url: Option<&String>) -> Option<String> {
    url.and_then(|u| safe_link(u)).map(str::to_owned)
}

impl From<&PanelBlock> for BlockView {
    fn from(b: &PanelBlock) -> Self {
        Self {
            kind: match b.kind {
                BlockKind::Text => BlockType::Text,
                BlockKind::Facts => BlockType::Facts,
                BlockKind::Links => BlockType::Links,
                BlockKind::Table => BlockType::Table,
                BlockKind::Checks => BlockType::Checks,
                BlockKind::Stamp => BlockType::Stamp,
            },
            title: b.title.clone(),
            body: b.body.clone(),
            items: b
                .items
                .iter()
                .map(|i| ItemView {
                    label: i.label.clone(),
                    value: i.value.clone(),
                    unit: i.unit.clone(),
                    url: link(i.url.as_ref()),
                })
                .collect(),
            columns: b.columns.clone(),
            rows: b
                .rows
                .iter()
                .map(|r| {
                    r.cells
                        .iter()
                        .map(|c| CellView {
                            text: c.text.clone(),
                            url: link(c.url.as_ref()),
                        })
                        .collect()
                })
                .collect(),
            checks: b.checks.clone(),
        }
    }
}

impl From<&CatalogPanel> for PanelView {
    fn from(p: &CatalogPanel) -> Self {
        let status = p.status.clone().unwrap_or_default();
        Self {
            blocks: status.blocks.iter().map(BlockView::from).collect(),
            observed_at: status.observed_at,
            source: status.source,
            error: status.error,
        }
    }
}

/// The `CatalogPanel` of one tab, as the viewer may read it; a refusal is
/// no tab. shortcut: the team namespace only, no public copy is written
/// yet (RFC 0020 §18); read `<public>/<ns>.<name>.<plugin>.<tab>` too when
/// the operator copies them.
pub(crate) async fn read_panel(
    client: &KubeClient,
    namespace: &str,
    name: &str,
    key: &str,
) -> Result<Option<PanelView>, ApiError> {
    let object = format!("{name}.{key}");
    if object.len() > 253 {
        return Ok(None);
    }
    match client.get_panel(namespace, &object).await {
        Ok(p) => Ok(Some(PanelView::from(&p))),
        Err(e) => refused_or(&e).map(|()| None),
    }
}

/// The keys (`<plugin>.<tab>`) of the plugins' tabs the viewer may read on
/// `namespace/name`, the reads side by side.
pub(crate) async fn readable_tabs(
    client: &KubeClient,
    plugins: &[PluginView],
    namespace: &str,
    name: &str,
) -> Result<Vec<String>, ApiError> {
    let keys: Vec<String> = plugins
        .iter()
        .flat_map(|p| p.tabs.iter().map(move |t| format!("{}.{}", p.id, t.id)))
        .collect();
    let reads =
        futures::future::join_all(keys.iter().map(|k| read_panel(client, namespace, name, k)))
            .await;
    let mut out = Vec::new();
    for (key, read) in keys.into_iter().zip(reads) {
        if read?.is_some() {
            out.push(key);
        }
    }
    Ok(out)
}

/// A plugin's tab of one project: `404` when the plugin is off, the tab
/// absent, or refused by the apiserver
#[utoipa::path(
    get,
    path = "/components/{namespace}/{name}/panels/{plugin}/{tab}",
    tag = "catalog",
    params(
        ("namespace" = String, Path, description = "The project's namespace"),
        ("name" = String, Path, description = "The project's name"),
        ("plugin" = String, Path, description = "The plugin's id"),
        ("tab" = String, Path, description = "The tab's id in the plugin's manifest"),
    ),
    responses(
        (status = 200, description = "The tab", body = PanelView),
        (status = 400, description = "Not a namespace or object name", body = ErrorBody),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Off, absent, or refused by the apiserver", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn get_component_panel(
    State(state): State<AppState>,
    viewer: Viewer,
    Path((namespace, name, plugin, tab)): Path<(String, String, String, String)>,
) -> Result<Json<PanelView>, ApiError> {
    if !dns(&namespace, 63, false) || !dns(&name, 253, true) {
        return Err(ApiError::BadRequest);
    }
    // Only a tab of an enabled plugin is relayed: nothing else reaches the apiserver.
    let known = state
        .plugins
        .iter()
        .any(|p| p.id == plugin && p.tabs.iter().any(|t| t.id == tab));
    if !known {
        return Err(ApiError::NotFound);
    }
    let client = client(&state, &viewer)?;
    read_panel(&client, &namespace, &name, &format!("{plugin}.{tab}"))
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}

#[cfg(test)]
mod tests {
    use catalog_api::panel::{PanelCell, PanelItem, PanelRow};

    use super::*;

    #[test]
    fn unknown_ids_stop_the_start_and_off_is_left_out() {
        let mut c = BTreeMap::new();
        c.insert("runbook".to_owned(), PluginOn { enabled: false });
        assert_eq!(enabled_plugins(&c), Ok(Vec::new()));
        c.insert("runbook".to_owned(), PluginOn { enabled: true });
        let got = enabled_plugins(&c).unwrap();
        assert_eq!(got.len(), 1);
        assert!(got[0].tabs.is_empty());
        c.insert("nope".to_owned(), PluginOn { enabled: true });
        assert!(enabled_plugins(&c).unwrap_err().contains("plugins.nope"));
    }

    #[test]
    fn only_https_links_leave() {
        let b = PanelBlock {
            kind: BlockKind::Links,
            title: None,
            body: None,
            items: vec![
                PanelItem {
                    label: "a".into(),
                    value: None,
                    unit: None,
                    url: Some("javascript:alert(1)".into()),
                },
                PanelItem {
                    label: "b".into(),
                    value: None,
                    unit: None,
                    url: Some("https://sonar.weebo.poc/x".into()),
                },
            ],
            columns: Vec::new(),
            rows: vec![PanelRow {
                cells: vec![PanelCell {
                    text: "c".into(),
                    url: Some("http://x".into()),
                }],
            }],
            checks: Vec::new(),
        };
        let v = BlockView::from(&b);
        assert_eq!(v.items[0].url, None);
        assert_eq!(v.items[1].url.as_deref(), Some("https://sonar.weebo.poc/x"));
        assert_eq!(v.rows[0][0].url, None);
    }
}
