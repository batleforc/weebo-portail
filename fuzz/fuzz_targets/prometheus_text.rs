//! T7 (RFC 0019 §7.1): whatever Uptime Kuma's `/metrics` answers, the
//! Prometheus text parser returns within its bounds and never panics.
#![no_main]

use catalog_domain::alerts::MAX_LABELS;
use catalog_domain::alerts::prometheus::{self, MAX_BYTES, MAX_LINES};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(samples) = prometheus::parse(data) {
        assert!(data.len() <= MAX_BYTES);
        assert!(samples.len() <= MAX_LINES);
        assert!(samples.iter().all(|s| !s.name.is_empty() && s.labels.len() <= MAX_LABELS));
    }
});
