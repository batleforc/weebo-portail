//! T6 (RFC 0008 §7.1): whatever a repository serves as its root file, the
//! parser returns within its bounds and never panics.
#![no_main]

use catalog_api::MAX_TECHNOLOGIES;
use catalog_domain::technologies::{self, MAX_FILE};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(entries) = technologies::parse_containerfile(data) {
        assert!(data.len() <= MAX_FILE);
        assert!(entries.len() <= MAX_TECHNOLOGIES);
        for (name, version) in &entries {
            assert!(!name.is_empty() && name.chars().count() <= 128);
            assert!(!version.is_empty() && version.chars().count() <= 64);
        }
        // Whatever was read stays bounded once collected and judged.
        let mut files = technologies::Files::default();
        files.read.push(technologies::FileEntries {
            path: "a/b".into(),
            file: technologies::TechFile::MiseLock,
            entries,
        });
        let techs = technologies::collect(&files, &[]);
        assert!(techs.len() <= MAX_TECHNOLOGIES);
        if let Some(c) = technologies::runtime_pinned(&techs) {
            assert!(c.message.chars().count() <= 1024);
        }
    }
});
