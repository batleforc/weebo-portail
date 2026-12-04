//! RFC 0020 §6.4: `CatalogPanel`, the tab of a plugin on a component or a
//! brick, written by the operator alone as typed blocks (§4.2) and read
//! with the person's token. Never HTML nor Markdown (T4).

use kube::CustomResource;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::TabTarget;

/// On a `CatalogPanel`: the plugin and the tab it shows.
pub const LABEL_PLUGIN: &str = "catalog.weebo.io/plugin";
pub const LABEL_TAB: &str = "catalog.weebo.io/tab";
/// Most serialized bytes of a panel's status (§6.4).
pub const MAX_PANEL_BYTES: usize = 64 * 1024;

/// One object per component, plugin and tab, named
/// `<component>.<plugin>.<tab>`, owned by its `Component`.
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "CatalogPanel",
    plural = "catalogpanels",
    namespaced,
    status = "CatalogPanelStatus",
    printcolumn = r#"{"name":"Plugin","type":"string","jsonPath":".spec.plugin"}"#,
    printcolumn = r#"{"name":"Tab","type":"string","jsonPath":".spec.tab"}"#,
    printcolumn = r#"{"name":"Observed","type":"string","jsonPath":".status.observedAt"}"#
)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPanelSpec {
    pub target: TabTarget,
    #[schemars(regex(pattern = r"^[a-z0-9]([a-z0-9-]{0,28}[a-z0-9])?$"))]
    pub plugin: String,
    #[schemars(regex(pattern = r"^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$"))]
    pub tab: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPanelStatus {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub blocks: Vec<PanelBlock>,
    /// When the source was read (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub observed_at: Option<String>,
    /// What was read (`sonarqube`, `kyverno`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub source: Option<String>,
    /// The last pass failed: why, the blocks being the last ones read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 1024))]
    pub error: Option<String>,
}

/// One block (§4.2), flat so the schema stays structural: `type` says
/// which fields count.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PanelBlock {
    #[serde(rename = "type")]
    pub kind: BlockKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 128))]
    pub title: Option<String>,
    /// `text`: plain text, never interpreted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 4096))]
    pub body: Option<String>,
    /// `facts` (label, value, unit) or `links` (label, url).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub items: Vec<PanelItem>,
    /// `table`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8), inner(length(max = 64)))]
    pub columns: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub rows: Vec<PanelRow>,
    /// `checks`: names of the plugin's checks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32), inner(length(max = 63)))]
    pub checks: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Text,
    Facts,
    Links,
    Table,
    Checks,
    Stamp,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PanelItem {
    #[schemars(length(max = 128))]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 256))]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 32))]
    pub unit: Option<String>,
    /// `https://` only (T4); the host is filtered by the writer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub url: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct PanelRow {
    #[schemars(length(max = 8))]
    pub cells: Vec<PanelCell>,
}

/// A table cell: text, a link when `url` is set.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
pub struct PanelCell {
    #[schemars(length(max = 256))]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^https://"), length(max = 2048))]
    pub url: Option<String>,
}
