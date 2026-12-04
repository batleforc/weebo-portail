//! `runbook` (RFC 0018 §4.2): the core's `CheckProvider`, as a plugin.

use catalog_api::{Check, Source};
use catalog_domain::build::CheckProvider;
use catalog_domain::operations::{self, RunbookFacts};

use crate::{ComponentFacts, Plugin, PluginError, Running};

pub struct Runbook;

impl Plugin for Runbook {
    fn manifest_yaml(&self) -> &'static str {
        include_str!("plugin.yaml")
    }

    fn start(&self, _: &toml::Table) -> Result<Box<dyn Running>, PluginError> {
        Ok(Box::new(Runbook))
    }
}

impl Running for Runbook {
    fn component_checks(&self, facts: &ComponentFacts<'_>) -> Option<Vec<Check>> {
        let Some(d) = &facts.status.descriptor else {
            return Some(Vec::new());
        };
        let deployed = facts
            .status
            .facets
            .iter()
            .any(|f| f.source == Source::Argocd);
        Some(operations::Runbook.checks(&RunbookFacts::of(d, deployed)))
    }
}
