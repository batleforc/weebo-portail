//! T5 (RFC 0014 §7.1): whatever a repository serves as a `package.json`,
//! the parser returns at most two bounded entries and never panics.
#![no_main]

use catalog_domain::technologies::{self, MAX_FILE};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(entries) = technologies::parse_package_json(data) {
        assert!(data.len() <= MAX_FILE);
        assert!(entries.len() <= 2);
        for (name, version) in &entries {
            assert!(!name.is_empty() && name.chars().count() <= 128);
            assert!(!version.is_empty() && version.chars().count() <= 64);
            assert!(!version.contains('+') || name == "node");
        }
    }
});
