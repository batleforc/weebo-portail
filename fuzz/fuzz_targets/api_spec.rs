//! RFC 0008 phase 4 (threats T5, T6): an API definition is a file of the
//! repository, written by a contributor. Whatever its bytes, judging it
//! returns within its bounds and never panics; and a descriptor's
//! `kind: API` documents give 16 entries at most.
#![no_main]

use catalog_domain::descriptor;
use catalog_domain::interfaces::spec_state;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for t in ["openapi", "asyncapi", "graphql", "other"] {
        spec_state(t, data);
    }
    if let Ok(p) = descriptor::parse(data) {
        assert!(p.hints.apis.len().saturating_add(p.hints.api_errors.len()) <= 17);
    }
});
