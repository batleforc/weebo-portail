//! T8 (RFC 0008 §7.1): whatever the end-of-life source answers, the parser
//! returns within its bounds, never panics, and keeps a `1.x` schema only.
#![no_main]

use catalog_domain::technologies::eol::{self, MAX_BYTES, MAX_RELEASES};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(releases) = eol::parse(data) {
        assert!(data.len() <= MAX_BYTES);
        assert!(releases.len() <= MAX_RELEASES);
        assert!(releases.iter().all(|r| !r.name.is_empty() && r.name.len() <= 32));
    }
    // An annotation is a parser too (the descriptor's fuzz target reaches
    // it through `catalog-info.yaml`; here directly).
    if let Ok(text) = std::str::from_utf8(data) {
        let a = catalog_domain::technologies::parse_annotation(text);
        assert!(a.len() <= catalog_domain::technologies::MAX_ANNOTATED);
    }
});
