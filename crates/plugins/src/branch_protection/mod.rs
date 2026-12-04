//! `branch-protection` (RFC 0010 §4.2): the core's `CheckProvider`, as a
//! plugin. A forge that did not answer keeps the last judgement.

use catalog_api::Check;
use catalog_domain::build::CheckProvider;
use catalog_domain::self_service;

use crate::{ComponentFacts, Plugin, PluginError, Running};

pub struct BranchProtection;

impl Plugin for BranchProtection {
    fn manifest_yaml(&self) -> &'static str {
        include_str!("plugin.yaml")
    }

    fn start(&self, _: &toml::Table) -> Result<Box<dyn Running>, PluginError> {
        Ok(Box::new(BranchProtection))
    }
}

impl Running for BranchProtection {
    fn component_checks(&self, facts: &ComponentFacts<'_>) -> Option<Vec<Check>> {
        facts
            .protected
            .map(|p| self_service::BranchProtection.checks(&p))
    }
}
