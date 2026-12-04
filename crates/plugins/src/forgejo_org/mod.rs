//! `forgejo-org` (RFC 0010 decision 11): the owner of an organization
//! offer, as a plugin's offer rule (RFC 0020 §6.7).

use crate::{OfferBehavior, Plugin, PluginError, Running, ServerValue};

pub struct ForgejoOrg;

/// `forgejo-org.owner`: `spec.ownerRef` is the viewer's `ForgejoUser`.
struct Owner;

impl OfferBehavior for Owner {
    fn server_set(&self) -> &'static [(&'static str, ServerValue)] {
        &[("spec.ownerRef", ServerValue::ForgejoUserRef)]
    }
}

impl Plugin for ForgejoOrg {
    fn manifest_yaml(&self) -> &'static str {
        include_str!("plugin.yaml")
    }

    fn start(&self, _: &toml::Table) -> Result<Box<dyn Running>, PluginError> {
        Ok(Box::new(ForgejoOrg))
    }

    fn offer_behavior(&self, rule: &str) -> Option<&'static dyn OfferBehavior> {
        (rule == "owner").then_some(&Owner)
    }
}

impl Running for ForgejoOrg {}
