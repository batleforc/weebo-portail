//! RFC 0020: the plugins. A plugin is a module of this crate with a
//! manifest (`<id>/plugin.yaml`), listed on one line of [`PLUGINS`] and
//! turned on by `[plugins.<id>]` in the operator's configuration. The chart
//! reads the same manifests (copied to its `plugins/` by `task recu`) for
//! the RBAC, the egress and the TOML.
//!
//! Phase 1: the checks of a component (`runbook`, `branch-protection`).
//! Phase 2: the kinds of the open ports (`alerts`, `eol`), the core's in
//! `kinds.yaml` and the plugins' in their manifests.

use std::collections::BTreeSet;

mod branch_protection;
pub mod docs;
mod forgejo_org;
mod manifest;
mod runbook;

pub use manifest::{Egress, Manifest, Needs, OfferDecl, Port, Provides, Rule, Side, SourceDecl};
pub use manifest::{PageDecl, TabDecl, TabOn};

/// The core's kinds (RFC 0020 §6.3).
pub const CORE_KINDS: &str = include_str!("../kinds.yaml");

/// One kind of an open port.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    pub kind: String,
    /// It reads with a token.
    #[serde(default)]
    pub token: bool,
    /// It may be woken by the alerts webhook.
    #[serde(default)]
    pub webhook: bool,
    /// The plugin that brings it; `None`: the core.
    #[serde(skip)]
    pub plugin: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CoreKinds {
    alerts: Vec<Kind>,
    eol: Vec<Kind>,
}

/// The kinds of `port`: the core's, then those of the enabled plugins. Two
/// with one name is an error (a plugin never replaces a core kind).
pub fn kinds(port: Port, enabled: &[Enabled]) -> Result<Vec<Kind>, PluginError> {
    let core: CoreKinds = serde_saphyr::from_str(CORE_KINDS)
        .map_err(|e| PluginError::Manifest(format!("kinds.yaml: {e}")))?;
    let mut all = match port {
        Port::Alerts => core.alerts,
        Port::Eol => core.eol,
    };
    for e in enabled {
        for s in e
            .manifest
            .provides
            .sources
            .iter()
            .filter(|s| s.port == port)
        {
            if all.iter().any(|k| k.kind == s.kind) {
                return Err(PluginError::config(
                    &e.manifest.id,
                    format!("kind {} is already brought", s.kind),
                ));
            }
            all.push(Kind {
                kind: s.kind.clone(),
                token: s.token,
                webhook: s.webhook,
                plugin: Some(e.manifest.id.clone()),
            });
        }
    }
    Ok(all)
}

/// Every plugin of the repository, one line each.
pub static PLUGINS: &[&dyn Plugin] = &[
    &runbook::Runbook,
    &branch_protection::BranchProtection,
    &forgejo_org::ForgejoOrg,
];

/// A plugin of this repository (RFC 0020 §6.2).
pub trait Plugin: Send + Sync + 'static {
    /// `include_str!("plugin.yaml")`.
    fn manifest_yaml(&self) -> &'static str;

    /// Checks `[plugins.<id>]` (already valid against the manifest's
    /// `config` schema, `enabled` removed) and prepares the state. An error
    /// stops the start, with the id.
    fn start(&self, config: &toml::Table) -> Result<Box<dyn Running>, PluginError>;

    /// The offer rule `rule` its manifest declares (`provides.offers`,
    /// §6.7); `None`: not one of its rules.
    fn offer_behavior(&self, rule: &str) -> Option<&'static dyn OfferBehavior> {
        let _ = rule;
        None
    }
}

/// What the portal sets in an offer's object, never the form (§6.7). A
/// closed list: the portal reads each one with the person's token, and a
/// rule never gives it a right of its own (T3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerValue {
    /// `{name: <login>}`: the viewer's `ForgejoUser` in the team namespace
    /// (RFC 0010 decision 11); none readable, the offer refuses.
    ForgejoUserRef,
}

/// An offer rule (RFC 0020 §6.7), named `<plugin>.<rule>` by an offer's
/// `behavior`.
pub trait OfferBehavior: Send + Sync {
    /// The paths the server sets, each from what: exactly the offer's
    /// `server_set`.
    fn server_set(&self) -> &'static [(&'static str, ServerValue)];
}

pub use catalog_application::plugins::{ComponentFacts, PluginChecks, Running};

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("plugin manifest: {0}")]
    Manifest(String),
    #[error("plugins.{0}: no such plugin in this portail ({1})")]
    Unknown(String, String),
    #[error("plugins.{id}: {message}")]
    Config { id: String, message: String },
}

impl PluginError {
    pub fn config(id: &str, message: impl Into<String>) -> Self {
        Self::Config {
            id: id.to_owned(),
            message: message.into(),
        }
    }
}

/// The manifests of a registry, each checked, ids unique.
pub fn manifests(registry: &[&dyn Plugin]) -> Result<Vec<Manifest>, PluginError> {
    let mut ids = BTreeSet::new();
    registry
        .iter()
        .map(|p| {
            let m = Manifest::parse(p.manifest_yaml())?;
            if !ids.insert(m.id.clone()) {
                return Err(PluginError::Manifest(format!("{}: id used twice", m.id)));
            }
            Ok(m)
        })
        .collect()
}

/// A plugin turned on by the configuration, its keys checked; not started.
pub struct Enabled {
    pub plugin: &'static dyn Plugin,
    pub manifest: Manifest,
    pub config: toml::Table,
}

impl Enabled {
    /// Starts it, for the projects pass (RFC 0020 §6.8 step 3).
    pub fn start(&self) -> Result<PluginChecks, PluginError> {
        Ok(PluginChecks {
            id: self.manifest.id.clone(),
            declared: self.manifest.provides.checks.clone(),
            tabs: self
                .manifest
                .provides
                .tabs
                .iter()
                .filter(|t| t.on == TabOn::Component)
                .map(|t| t.id.clone())
                .collect(),
            running: self.plugin.start(&self.config)?,
        })
    }
}

/// `[plugins.*]` against the registry (RFC 0020 §6.8, steps 1 and 2): an
/// unknown id, a key the manifest's schema refuses, a secret outside
/// `/run/secrets/plugins/<id>/` or a missing `needs.features` plugin is an
/// error. Absent or `enabled = false`: off, and its keys are not checked.
pub fn configure(
    registry: &[&'static dyn Plugin],
    config: &toml::Table,
) -> Result<Vec<Enabled>, PluginError> {
    let manifests = manifests(registry)?;
    if let Some(unknown) = config
        .keys()
        .find(|k| !manifests.iter().any(|m| m.id == **k))
    {
        let known: Vec<&str> = manifests.iter().map(|m| m.id.as_str()).collect();
        return Err(PluginError::Unknown(
            unknown.clone(),
            format!("known: {}", known.join(", ")),
        ));
    }
    let mut on = Vec::new();
    for (plugin, manifest) in registry.iter().zip(manifests) {
        let id = manifest.id.clone();
        let Some(value) = config.get(&id) else {
            continue;
        };
        let mut table = value
            .as_table()
            .cloned()
            .ok_or_else(|| PluginError::config(&id, "must be a table"))?;
        match table.remove("enabled") {
            Some(toml::Value::Boolean(true)) => {}
            None | Some(toml::Value::Boolean(false)) => continue,
            Some(_) => return Err(PluginError::config(&id, "enabled: must be a boolean")),
        }
        manifest.check_config(&table)?;
        on.push(Enabled {
            plugin: *plugin,
            manifest,
            config: table,
        });
    }
    for e in &on {
        if let Some(missing) = e
            .manifest
            .needs
            .features
            .iter()
            .find(|f| !on.iter().any(|o| o.manifest.id == **f))
        {
            return Err(PluginError::config(
                &e.manifest.id,
                format!("needs plugin {missing}, which is off"),
            ));
        }
    }
    kinds(Port::Alerts, &on)?;
    kinds(Port::Eol, &on)?;
    Ok(on)
}

#[cfg(test)]
mod tests;
