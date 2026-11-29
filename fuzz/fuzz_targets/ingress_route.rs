//! RFC 0008 phase 4 (threat T12): an `IngressRoute` and its `match` rules
//! are untrusted input to the operator. Whatever JSON it holds, `route`
//! returns within its bounds and never panics; a host it keeps is a lower
//! case host name, and it ties only by its label.
#![no_main]

use catalog_api::MAX_HOSTS;
use catalog_domain::interfaces::{exposed_hosts, match_hosts, route};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(rule) = std::str::from_utf8(data)
        && let Some(hosts) = match_hosts(rule)
    {
        assert!(hosts.iter().all(|h| !h.is_empty() && h.len() <= 253 && !h.contains('`')));
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else {
        return;
    };
    let Some(r) = route(&value) else {
        return;
    };
    assert!(r.hosts.len() <= MAX_HOSTS);
    assert!(r.hosts.iter().all(|h| *h == h.to_ascii_lowercase()));
    let label = r.component.clone().unwrap_or_default();
    let (ns, name) = label.split_once('.').unwrap_or(("", ""));
    assert!(exposed_hosts(ns, name, std::slice::from_ref(&r), |_| false).is_empty());
    assert!(exposed_hosts(ns, name, std::slice::from_ref(&r), |_| true).len() <= MAX_HOSTS);
});
