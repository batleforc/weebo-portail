//! Gatus' `GET /api/v1/endpoints/statuses` (RFC 0019 [R9]): one entry per
//! endpoint, `name`, `group` and its `results` (oldest first); an endpoint
//! whose last result failed is a firing alert (`warning`). The response
//! schema is not documented (§6.P.7): only these fields are read, the
//! rest ignored; anything else is `unexpected answer`.

use std::collections::BTreeMap;

use catalog_api::AlertSeverity;
use catalog_domain::alerts::FiringAlert;
use serde::Deserialize;

pub(super) const PATH: &str = "/api/v1/endpoints/statuses";

#[derive(Deserialize)]
struct Endpoint {
    name: String,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    results: Vec<Outcome>,
}

#[derive(Deserialize)]
struct Outcome {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    errors: Vec<String>,
}

pub(crate) fn parse(body: &[u8]) -> Result<Vec<FiringAlert>, String> {
    let list: Vec<Endpoint> =
        serde_json::from_slice(body).map_err(|_| "unexpected answer".to_owned())?;
    Ok(list
        .into_iter()
        .filter_map(|e| {
            let last = e.results.last().filter(|r| !r.success)?;
            let mut labels = BTreeMap::from([("name".to_owned(), e.name.clone())]);
            if let Some(g) = e.group {
                labels.insert("group".to_owned(), g);
            }
            Some(FiringAlert {
                name: e.name,
                severity: AlertSeverity::Warning,
                since: None,
                summary: last.errors.first().cloned(),
                link: None,
                labels,
            })
        })
        .collect())
}
