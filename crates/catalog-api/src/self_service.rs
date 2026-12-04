//! `SelfServiceOffer` (RFC 0010 §5.1, §6.1): what a team may ask the
//! platform for. The spec is an offer of the chart (`selfService.offers`),
//! written by the operator alone; the status says, per team, whether the
//! offer is open, and carries the target CRD's schema, which users cannot
//! read themselves (decision 17). Read by every signed-in user through
//! `catalog-selfservice-reader` (threat T8, accepted).

use kube::CustomResource;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Condition;

/// Most teams in an offer's status (RFC 0010 §6.1).
pub const MAX_TEAMS: usize = 256;
/// Most fields of an offer.
pub const MAX_FIELDS: usize = 32;
/// The heartbeat key of the offers pass: past three resyncs without it,
/// the portal shows every offer `Unknown`, closed (RFC 0010 §4.3).
pub const SOURCE_SELF_SERVICE: &str = "self-service";

/// The reasons of RFC 0010 §4.2 and §4.3.
pub mod reason {
    pub const OPEN: &str = "Open";
    pub const NOT_IN_APP_PROJECT: &str = "NotInAppProject";
    pub const CRD_MISSING: &str = "CrdMissing";
    pub const DENIED_BY_POLICY: &str = "DeniedByPolicy";
    pub const UNKNOWN: &str = "Unknown";
    pub const INVALID_OFFER: &str = "InvalidOffer";
}

/// One offer (RFC 0010 §4.1). Field names follow the chart's
/// `selfService.offers` as the RFC writes them (`server_set`, `same_as`):
/// one shape from the values to this object, no conversion.
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[kube(
    group = "catalog.weebo.io",
    version = "v1alpha1",
    kind = "SelfServiceOffer",
    status = "SelfServiceOfferStatus",
    printcolumn = r#"{"name":"Open","type":"integer","jsonPath":".status.open"}"#,
    printcolumn = r#"{"name":"Closed","type":"integer","jsonPath":".status.closed"}"#,
    printcolumn = r#"{"name":"Reason","type":"string","jsonPath":".status.conditions[?(@.type==\"Ready\")].reason"}"#
)]
#[serde(deny_unknown_fields)]
pub struct SelfServiceOfferSpec {
    /// `[a-z0-9-]{1,40}`; the object's name.
    #[schemars(length(max = 40))]
    pub id: String,
    #[schemars(length(max = 128))]
    pub title: String,
    /// The kind of the object the offer produces.
    pub kind: OfferKind,
    /// The file at the root of the team repository, `{name}` in it.
    #[schemars(length(max = 128))]
    pub file: String,
    #[schemars(length(max = 32))]
    pub fields: Vec<OfferField>,
    /// Paths the server sets, never a field (phase 3: `spec.ownerRef`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub server_set: Vec<String>,
    /// RFC 0020 §6.7: the offer rule that sets `server_set`,
    /// `<plugin>.<rule>` (`forgejo-org.owner`). Absent with a `server_set`:
    /// the deprecated alias of `forgejo-org.owner` on a `ForgejoOrganization`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 94))]
    pub behavior: Option<String>,
    /// The `*NamespacePolicy` kind of the target operator, evaluated with
    /// empty references (RFC 0010 §6.1); absent: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<OfferKind>,
}

/// A kind, and its plural when it is not the lower-case kind plus `s`
/// (`ies` after a consonant `y`).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfferKind {
    #[schemars(length(max = 253))]
    pub group: String,
    #[schemars(length(max = 63))]
    pub version: String,
    #[schemars(length(max = 63))]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 63))]
    pub plural: Option<String>,
}

impl OfferKind {
    /// The resource name (`components`, `forgejonamespacepolicies`).
    pub fn plural(&self) -> String {
        if let Some(p) = &self.plural {
            return p.clone();
        }
        let k = self.kind.to_lowercase();
        match k.strip_suffix('y') {
            Some(stem) if !stem.ends_with(['a', 'e', 'i', 'o', 'u']) => format!("{stem}ies"),
            _ => format!("{k}s"),
        }
    }

    /// The CRD's name: `<plural>.<group>`.
    pub fn crd_name(&self) -> String {
        format!("{}.{}", self.plural(), self.group)
    }

    /// `group/version`.
    pub fn api_version(&self) -> String {
        format!("{}/{}", self.group, self.version)
    }
}

/// One field of the form (RFC 0010 §4.1, §7.3).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfferField {
    /// `metadata.name` or under `spec.`; `[n]` indexes a list
    /// (`spec.locations[0].slug`).
    #[schemars(length(max = 128))]
    pub path: String,
    #[schemars(length(max = 64))]
    pub label: String,
    #[serde(rename = "type")]
    pub type_: FieldType,
    #[serde(default)]
    pub required: bool,
    /// `enum` only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32), inner(length(max = 63)))]
    pub values: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 256))]
    pub default: Option<String>,
    /// `int` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    /// Exactly `{team}` or `{team}-*`: bounds the value by the chosen team.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 4))]
    pub names: Vec<String>,
    /// Takes the value of that other field (lower-cased).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 128))]
    pub same_as: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FieldType {
    DnsLabel,
    Slug,
    Enum,
    Int,
    Text,
    /// `true` or `false`, rendered as a boolean (RFC 0011 §4.1).
    Bool,
}

/// What the operator says of an offer. Written only when it changes:
/// `observedAt` is the time of that change; the pass's freshness is its
/// `self-service` beat in the index (RFC 0009 V4).
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SelfServiceOfferStatus {
    /// `Ready`: `False` with `InvalidOffer` for an offer that breaks §4.3.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 4))]
    pub conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 64))]
    pub observed_at: Option<String>,
    /// The target CRD's version and generation (`v1alpha1/3`): the key of
    /// the portal's compiled validator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(max = 128))]
    pub crd_version: Option<String>,
    /// The target CRD's `openAPIV3Schema`, as the apiserver serves it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "any_object")]
    pub schema: Option<serde_json::Value>,
    /// Counts of `teams`, for `kubectl get`.
    #[serde(default)]
    pub open: u32,
    #[serde(default)]
    pub closed: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 256))]
    pub teams: Vec<OfferTeam>,
}

/// The state of an offer for one team.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfferTeam {
    #[schemars(length(max = 63))]
    pub team: String,
    pub open: bool,
    /// `Open`, `NotInAppProject`, `CrdMissing`, `DeniedByPolicy`, `Unknown`.
    #[schemars(length(max = 64))]
    pub reason: String,
    /// The team repository (`{team}/platform`): one per team, so here
    /// rather than once per offer.
    #[serde(default)]
    pub team_repo: TeamRepo,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq, JsonSchema)]
pub struct TeamRepo {
    /// The forge's `protected` of its branch; absent: no answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
}

fn any_object(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "object",
        "x-kubernetes-preserve-unknown-fields": true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(k: &str) -> OfferKind {
        OfferKind {
            group: "g.io".into(),
            version: "v1".into(),
            kind: k.into(),
            plural: None,
        }
    }

    #[test]
    fn plurals_follow_the_apiserver_default() {
        assert_eq!(kind("Component").crd_name(), "components.g.io");
        assert_eq!(
            kind("ForgejoNamespacePolicy").plural(),
            "forgejonamespacepolicies"
        );
        assert_eq!(kind("Gateway").plural(), "gateways");
        let mut k = kind("Odd");
        k.plural = Some("odds".into());
        assert_eq!(k.plural(), "odds");
    }
}
