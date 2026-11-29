//! RFC 0009 phase 3: a Longhorn `Volume` is untrusted input to the
//! operator. Whatever JSON it holds, `usage::volume` returns within its
//! bounds (DNS names, a size above zero) and never panics, nor does the
//! percent or the `WorkspaceUsage` built from it.
#![no_main]

use catalog_domain::usage::{self, volume};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else {
        return;
    };
    if let Some(v) = volume(&value) {
        assert!(v.size > 0);
        assert!(v.namespace.len() <= 63 && v.pvc.len() <= 253);
        let out = usage::usages(&[v.namespace.clone()], &[v.clone()], &[]);
        assert_eq!(out[&v.namespace].volumes[0].percent, usage::percent(v.allocated, v.size));
    }
});
