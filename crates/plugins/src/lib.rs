//! RFC 0020: the plugins. A plugin is a module of this crate with a
//! manifest (`<id>/plugin.yaml`), listed on one line of [`PLUGINS`] and
//! turned on by `[plugins.<id>]` in the operator's configuration. The chart
//! reads the same manifests (copied to its `plugins/` by `task recu`) for
//! the RBAC, the egress and the TOML.
//!
//! Phase 0: the contract, the manifest and the configuration; no plugin
//! yet, nothing runs.

use std::collections::BTreeSet;

mod manifest;

pub use manifest::{Egress, Manifest, Needs, OfferDecl, Port, Provides, Rule, Side, SourceDecl};
pub use manifest::{PageDecl, TabDecl, TabOn};

/// Every plugin of the repository, one line each.
pub static PLUGINS: &[&dyn Plugin] = &[];

/// A plugin of this repository (RFC 0020 §6.2).
pub trait Plugin: Send + Sync + 'static {
    /// `include_str!("plugin.yaml")`.
    fn manifest_yaml(&self) -> &'static str;

    /// Checks `[plugins.<id>]` (already valid against the manifest's
    /// `config` schema, `enabled` removed) and prepares the state. An error
    /// stops the start, with the id.
    fn start(&self, config: &toml::Table) -> Result<Box<dyn Running>, PluginError>;
}

/// A started plugin. Phase 1 gives it its pass.
pub trait Running: Send + Sync {}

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
    pub fn start(&self) -> Result<Box<dyn Running>, PluginError> {
        self.plugin.start(&self.config)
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
    Ok(on)
}

#[cfg(test)]
mod tests;
