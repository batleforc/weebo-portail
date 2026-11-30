//! Uptime Kuma's `GET /metrics` (RFC 0019 [R10]): its API key as the
//! password of a basic auth; each `monitor_status` sample at `0` (down) is
//! a firing alert (`warning`), named and attached by its `monitor_name`
//! (`<namespace>/<component>`). The text is parsed by
//! `catalog_domain::alerts::prometheus`, bounded and fuzzed.

use std::collections::BTreeMap;

use catalog_api::AlertSeverity;
use catalog_domain::alerts::FiringAlert;
use catalog_domain::alerts::prometheus;

pub(super) const PATH: &str = "/metrics";

pub(crate) fn parse(body: &[u8]) -> Result<Vec<FiringAlert>, String> {
    let samples = prometheus::parse(body).map_err(|e| e.to_string())?;
    Ok(samples
        .into_iter()
        .filter(|s| s.name == "monitor_status" && s.value == 0.0)
        .filter_map(|s| {
            let monitor = s.labels.get("monitor_name")?.clone();
            Some(FiringAlert {
                name: monitor.clone(),
                severity: AlertSeverity::Warning,
                since: None,
                summary: None,
                link: None,
                labels: BTreeMap::from([("monitor_name".to_owned(), monitor)]),
            })
        })
        .collect())
}
