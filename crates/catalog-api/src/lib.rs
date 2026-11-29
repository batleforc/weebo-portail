//! Types of `catalog.weebo.io`, shared by the operator and the portal
//! (RFC 0007 §6.1): the `Resource` CRD and the `catalog-index` ConfigMap.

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
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Argocd,
}

impl Source {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Argocd => "argocd",
        }
    }
}

/// `https://` links only: anything else (`javascript:`, `data:`, relative)
/// is dropped (threat T9). The portal applies it again before answering.
pub fn safe_link(link: &str) -> Option<&str> {
    link.strip_prefix("https://")
        .filter(|rest| !rest.is_empty() && !rest.starts_with('/'))
        .map(|_| link)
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

    /// The oldest beat: what "updated at" honestly means when one source
    /// lags. `None` when no source ever beat.
    pub fn updated_at(&self) -> Option<Timestamp> {
        self.heartbeat.values().min().copied()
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
