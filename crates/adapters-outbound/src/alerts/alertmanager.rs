//! Alertmanager's API v2 (RFC 0019 [R6]): `GET /api/v2/alerts` of the
//! firing ones only. Its `gettableAlert`: `labels`, `annotations.summary`,
//! `startsAt`, `generatorURL`; anything else is ignored.

use std::collections::BTreeMap;

use catalog_domain::alerts::{FiringAlert, bounded_labels, severity_of};
use serde::Deserialize;

pub(super) const PATH: &str = "/api/v2/alerts";
/// Grafana's built-in Alertmanager (RFC 0019 §6.P.6, to confirm).
pub(super) const GRAFANA_PATH: &str = "/api/alertmanager/grafana/api/v2/alerts";
/// Firing, not silenced, not inhibited (RFC 0019 §4.2).
pub(super) const QUERY: &str = "active=true&silenced=false&inhibited=false";

#[derive(Deserialize)]
struct Gettable {
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    annotations: BTreeMap<String, String>,
    #[serde(rename = "startsAt", default)]
    starts_at: Option<String>,
    #[serde(rename = "generatorURL", default)]
    generator_url: Option<String>,
}

/// The alerts of an answer; `unexpected answer` when it is not one.
pub(crate) fn parse(body: &[u8]) -> Result<Vec<FiringAlert>, String> {
    let list: Vec<Gettable> =
        serde_json::from_slice(body).map_err(|_| "unexpected answer".to_owned())?;
    Ok(list
        .into_iter()
        .map(|a| FiringAlert {
            name: a.labels.get("alertname").cloned().unwrap_or_default(),
            severity: severity_of(a.labels.get("severity").map(String::as_str)),
            since: a.starts_at,
            summary: a.annotations.get("summary").cloned(),
            link: a.generator_url,
            labels: bounded_labels(&a.labels),
        })
        .collect())
}
