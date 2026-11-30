//! RFC 0012 (threat T2): whatever the team and the value, a path's field
//! is typed before it is put into a step's template: an accepted name is a
//! DNS label, so the slug it feeds is exactly `<team>/<name>`, with no `/`
//! or space of its own; and a path read from a configuration (any JSON)
//! is checked without a panic.
#![no_main]

use std::collections::BTreeMap;

use catalog_domain::paths::{check_path, step_values, PathSpec};
use catalog_domain::self_service::dns_label;
use libfuzzer_sys::fuzz_target;

const PATH: &str = r#"{ "id": "nouveau-projet", "title": "Nouveau projet",
  "fields": [{ "id": "name", "label": "Nom", "type": "dns-label", "required": true }],
  "steps": [{ "offer": "component", "values": {
    "metadata.name": "{name}", "spec.locations[0].slug": "{team}/{name}" } }],
  "links": [{ "label": "Che", "url": "https://cde.dev.weebo.poc/#{team}/{name}" }] }"#;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(spec) = serde_json::from_str::<PathSpec>(text) {
        let _ = check_path(&spec).is_ok();
    }
    let path: PathSpec = serde_json::from_str(PATH).unwrap();
    let (team, name) = text.split_once('\u{1f}').unwrap_or((text, ""));
    let sent = BTreeMap::from([("name".to_owned(), name.to_owned())]);
    if let Ok(filled) = step_values(&path, team, &sent) {
        assert!(dns_label(name), "{name:?}");
        assert_eq!(filled.steps[0]["metadata.name"], name);
        assert_eq!(filled.steps[0]["spec.locations[0].slug"], format!("{team}/{name}"));
        assert!(filled.links[0].1.starts_with("https://cde.dev.weebo.poc/#"));
    }
});
