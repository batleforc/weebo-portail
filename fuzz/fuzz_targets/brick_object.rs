//! RFC 0007 phase 4 (threats T7, T12): a CR of angos, BatleHub or Authentik
//! is untrusted input to the operator. Whatever JSON it holds,
//! `objects::object` returns within its bounds and never panics, nor do the
//! facets and the `objects` check built from it.
#![no_main]

use catalog_api::{MAX_FACETS, Source};
use catalog_domain::objects::{object, object_facets, objects_check};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else {
        return;
    };
    let Some(o) = object(Source::Angos, &value) else {
        return;
    };
    assert!(o.namespace.len() <= 63 && o.name.len() <= 253);
    assert!(o.component.as_ref().is_none_or(|c| c.len() <= 63 + 1 + 253));
    let target = o.component.clone().unwrap_or_default();
    let (ns, name) = target.split_once('.').unwrap_or(("", ""));
    let facets = object_facets(ns, name, std::slice::from_ref(&o), |_| true);
    assert!(facets.len() <= MAX_FACETS);
    if let Some(c) = objects_check(&facets) {
        assert!(c.message.chars().count() <= 1024);
    }
});
