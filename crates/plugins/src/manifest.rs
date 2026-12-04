//! The manifest of a plugin (RFC 0020 §6.1): what it brings and what it
//! needs, read by the Rust (`include_str!`) and by the chart (`.Files.Get`).

use std::collections::BTreeSet;

use catalog_domain::alerts::source_url_ok;
use serde::Deserialize;
use serde_json::Value;

use crate::PluginError;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// A DNS label of 1 to 30 characters; it never changes.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub provides: Provides,
    #[serde(default)]
    pub needs: Needs,
    /// The JSON schema of `[plugins.<id>]`, `enabled` aside.
    #[serde(default = "no_keys")]
    pub config: Value,
    #[serde(default)]
    pub metrics: Vec<String>,
    #[serde(default)]
    pub side: Side,
    /// RFC 0020 §9: shows people (authors, on-call).
    #[serde(default)]
    pub personal_data: bool,
}

fn no_keys() -> Value {
    serde_json::json!({ "type": "object", "additionalProperties": false })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provides {
    #[serde(default)]
    pub tabs: Vec<TabDecl>,
    #[serde(default)]
    pub pages: Vec<PageDecl>,
    /// Full check names: `<id>` or `<id>-<name>` (§6.5, T1).
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub facets: bool,
    #[serde(default)]
    pub sources: Vec<SourceDecl>,
    #[serde(default)]
    pub offers: Vec<OfferDecl>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabDecl {
    pub id: String,
    pub title: String,
    pub on: TabOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabOn {
    Component,
    Brick,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageDecl {
    pub id: String,
    pub title: String,
}

/// The open ports (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Port {
    Alerts,
    Eol,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDecl {
    pub port: Port,
    pub kind: String,
    /// It reads with a token: `token_file` is then required.
    #[serde(default)]
    pub token: bool,
    /// §15 decision 10: the source may be woken by the RFC 0019 webhook.
    #[serde(default)]
    pub webhook: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferDecl {
    /// The rule's id: an offer names it `<plugin>.<id>` (`behavior`).
    pub id: String,
    /// The only kind of offer it applies to.
    pub group: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    #[serde(default)]
    pub egress: Vec<Egress>,
    #[serde(default)]
    pub rbac: Vec<Rule>,
    /// Configuration keys that name a file under `/run/secrets/plugins/<id>/`.
    #[serde(default)]
    pub secrets: Vec<String>,
    /// Other plugins that must be on.
    #[serde(default)]
    pub features: Vec<String>,
}

/// `{from: config.<key>}`: the host of that key's URL; or a fixed host.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Egress {
    From { from: String },
    Host { host: String, port: u16 },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rule {
    pub api_groups: Vec<String>,
    pub resources: Vec<String>,
    pub verbs: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Operator,
    Portal,
    Both,
}

/// T2: what a plugin may be granted; writing is the operator's own, through
/// the core writers.
const READ_VERBS: &[&str] = &["get", "list", "watch"];

fn dns_label(s: &str, max: usize) -> bool {
    (1..=max).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

fn unique<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), &'a str> {
    let mut seen = BTreeSet::new();
    for n in names {
        if !seen.insert(n) {
            return Err(n);
        }
    }
    Ok(())
}

impl Manifest {
    /// Parses and checks one manifest.
    pub fn parse(yaml: &str) -> Result<Self, PluginError> {
        let m: Self =
            serde_saphyr::from_str(yaml).map_err(|e| PluginError::Manifest(e.to_string()))?;
        m.check()
            .map_err(|e| PluginError::Manifest(format!("{}: {e}", m.id)))?;
        Ok(m)
    }

    /// The keys of `config.properties`.
    fn keys(&self) -> BTreeSet<&str> {
        self.config
            .get("properties")
            .and_then(Value::as_object)
            .map(|p| p.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    fn check(&self) -> Result<(), String> {
        if !dns_label(&self.id, 30) {
            return Err("id: a DNS label of 1 to 30 characters".into());
        }
        if !(1..=40).contains(&self.title.chars().count()) {
            return Err("title: 1 to 40 characters".into());
        }
        let p = &self.provides;
        for (what, ids) in [
            (
                "tabs",
                p.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ),
            ("pages", p.pages.iter().map(|t| t.id.as_str()).collect()),
            ("offers", p.offers.iter().map(|t| t.id.as_str()).collect()),
        ] {
            if let Some(bad) = ids.iter().find(|i| !dns_label(i, 63)) {
                return Err(format!("provides.{what}: {bad:?} is no DNS label"));
            }
            unique(ids.into_iter()).map_err(|d| format!("provides.{what}: {d} twice"))?;
        }
        let titles = p.tabs.iter().map(|t| (&t.id, &t.title));
        if let Some((id, _)) = titles
            .chain(p.pages.iter().map(|t| (&t.id, &t.title)))
            .find(|(_, t)| !(1..=40).contains(&t.chars().count()))
        {
            return Err(format!("provides: {id}: a title of 1 to 40 characters"));
        }
        let prefix = format!("{}-", self.id);
        if let Some(c) = p.checks.iter().find(|c| {
            !(**c == self.id || c.strip_prefix(&prefix).is_some_and(|n| dns_label(n, 63)))
        }) {
            return Err(format!(
                "provides.checks: {c:?} is not {0} nor {0}-<name>",
                self.id
            ));
        }
        unique(p.checks.iter().map(String::as_str))
            .map_err(|d| format!("provides.checks: {d} twice"))?;
        let metric = format!("weebo_plugin_{}_", self.id.replace('-', "_"));
        if let Some(m) = self.metrics.iter().find(|m| {
            m.strip_prefix(&metric).is_none_or(|rest| {
                rest.is_empty()
                    || !rest
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            })
        }) {
            return Err(format!("metrics: {m:?} must be {metric}<name>"));
        }
        for r in &self.needs.rbac {
            let wild = |v: &[String]| v.iter().any(|s| s.contains('*'));
            if wild(&r.api_groups) || wild(&r.resources) || wild(&r.verbs) {
                return Err("needs.rbac: no *".into());
            }
            if r.resources
                .iter()
                .any(|s| s == "secrets" || s.starts_with("secrets/"))
            {
                return Err("needs.rbac: never secrets (T2)".into());
            }
            if let Some(v) = r.verbs.iter().find(|v| !READ_VERBS.contains(&v.as_str())) {
                return Err(format!("needs.rbac: verb {v} (get, list, watch only, T2)"));
            }
            if r.api_groups.is_empty() || r.resources.is_empty() || r.verbs.is_empty() {
                return Err("needs.rbac: apiGroups, resources and verbs are required".into());
            }
        }
        if self.config.get("type").and_then(Value::as_str) != Some("object")
            || self.config.get("additionalProperties") != Some(&Value::Bool(false))
        {
            return Err("config: type object, additionalProperties false".into());
        }
        if self.keys().contains("enabled") {
            return Err("config: enabled is the registry's key".into());
        }
        jsonschema::validator_for(&self.config).map_err(|e| format!("config: {e}"))?;
        let keys = self.keys();
        for e in &self.needs.egress {
            match e {
                Egress::From { from } => {
                    let key = from.strip_prefix("config.").unwrap_or_default();
                    if !keys.contains(key) {
                        return Err(format!("needs.egress: {from} is no config key"));
                    }
                }
                Egress::Host { host, port } => {
                    if *port == 0
                        || !source_url_ok(&format!("https://{host}"))
                        || host.contains(['/', ':'])
                    {
                        return Err(format!("needs.egress: {host:?} is no host"));
                    }
                }
            }
        }
        if let Some(s) = self
            .needs
            .secrets
            .iter()
            .find(|s| !keys.contains(s.as_str()))
        {
            return Err(format!("needs.secrets: {s} is no config key"));
        }
        if let Some(s) = p.sources.iter().find(|s| !dns_label(&s.kind, 30)) {
            return Err(format!("provides.sources: {:?} is no DNS label", s.kind));
        }
        if let Some(f) = self.needs.features.iter().find(|f| **f == self.id) {
            return Err(format!("needs.features: {f} needs itself"));
        }
        Ok(())
    }

    /// `[plugins.<id>]` without `enabled` (§6.8 step 2): the manifest's
    /// schema, then the URLs of the egress keys (`https://` or
    /// `http://*.svc`, T3) and the secret files (T8).
    pub fn check_config(&self, table: &toml::Table) -> Result<(), PluginError> {
        let err = |m: String| PluginError::config(&self.id, m);
        let value = serde_json::to_value(table).map_err(|e| err(e.to_string()))?;
        let validator = jsonschema::validator_for(&self.config).map_err(|e| err(e.to_string()))?;
        if let Some(e) = validator.iter_errors(&value).next() {
            let at = e.instance_path().to_string();
            return Err(err(format!("{}: {e}", at.trim_start_matches('/'))));
        }
        for e in &self.needs.egress {
            let Egress::From { from } = e else { continue };
            let key = from.trim_start_matches("config.");
            if let Some(url) = table.get(key)
                && !url.as_str().is_some_and(source_url_ok)
            {
                return Err(err(format!(
                    "{key}: https://<host> or http://<svc>.<ns>.svc only"
                )));
            }
        }
        let dir = format!("/run/secrets/plugins/{}/", self.id);
        for key in &self.needs.secrets {
            if let Some(path) = table.get(key) {
                let ok = path.as_str().is_some_and(|p| {
                    p.strip_prefix(&dir).is_some_and(|rest| {
                        !rest.is_empty()
                            && !rest
                                .split('/')
                                .any(|c| c.is_empty() || c == ".." || c == ".")
                    })
                });
                if !ok {
                    return Err(err(format!("{key}: a file under {dir}")));
                }
            }
        }
        Ok(())
    }
}
