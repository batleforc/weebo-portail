//! RFC 0010 phase 1 (threat T4): whatever the team and the values, the
//! object of an offer is built in types: when it is accepted, its YAML
//! reads back as the same object, its namespace is the team's, its file
//! name stays in `[a-z0-9._-]` without `/`; and an offer read from a CR
//! (any JSON) is checked without a panic.
#![no_main]

use std::collections::BTreeMap;

use catalog_api::self_service::SelfServiceOfferSpec;
use catalog_domain::self_service::{build_object, check_offer, convert, file_name, to_yaml};
use libfuzzer_sys::fuzz_target;

const OFFER: &str = r#"{ "id": "component", "title": "t",
  "kind": { "group": "catalog.weebo.io", "version": "v1alpha1", "kind": "Component" },
  "file": "selfservice-component-{name}.yaml",
  "fields": [
    { "path": "metadata.name", "label": "Nom", "type": "dns-label", "required": true, "names": ["{team}-*"] },
    { "path": "spec.locations[0].forge", "label": "Forge", "type": "enum", "values": ["forgejo", "github"], "default": "forgejo" },
    { "path": "spec.locations[0].slug", "label": "Dépôt", "type": "slug", "required": true },
    { "path": "spec.description", "label": "Description", "type": "text" },
    { "path": "spec.replicas", "label": "Répliques", "type": "int", "min": 1, "max": 3 } ] }"#;

const PATHS: [&str; 6] = [
    "metadata.name",
    "spec.locations[0].forge",
    "spec.locations[0].slug",
    "spec.description",
    "spec.replicas",
    "metadata.namespace",
];

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(spec) = serde_json::from_str::<SelfServiceOfferSpec>(text) {
        let _ = check_offer(&spec).is_ok();
    }
    if let Ok(schema) = serde_json::from_str::<serde_json::Value>(text) {
        let _ = convert(&schema);
    }
    let offer: SelfServiceOfferSpec = serde_json::from_str(OFFER).unwrap();
    let mut parts = text.split('\u{1f}');
    let team = parts.next().unwrap_or_default();
    let values: BTreeMap<String, String> = PATHS
        .iter()
        .zip(parts)
        .map(|(p, v)| ((*p).to_owned(), v.to_owned()))
        .collect();
    if let Ok((object, name)) = build_object(&offer, team, &values) {
        assert_eq!(object["metadata"]["namespace"], format!("team-{team}"));
        let yaml = to_yaml(&object).unwrap();
        let back: serde_json::Value = serde_saphyr::from_str(&yaml).unwrap();
        assert_eq!(back, object, "{yaml}");
        let file = file_name(&offer, &name);
        assert!(file
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')));
    }
});
