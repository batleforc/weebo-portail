//! RFC 0008 phase 4 (threat T4): a `$text` is a path written by a
//! contributor. Whatever it is, `RepoPath::parse` never panics, and what it
//! accepts stays inside the repository: no `..` nor `.` segment, not
//! absolute, no scheme, no `%`, 200 bytes at most, a closed alphabet.
#![no_main]

use catalog_domain::interfaces::{Definition, RepoPath, classify};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(p) = RepoPath::parse(text) {
        let s = p.as_str();
        assert!(!s.is_empty() && s.len() <= 200);
        assert!(!s.starts_with('/') && !s.contains(':') && !s.contains('%'));
        assert!(s.split('/').all(|seg| !seg.is_empty() && seg != ".." && seg != "."));
        assert!(
            s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        );
    }
    match classify(text) {
        Definition::Url(Some(link)) => assert!(link.starts_with("https://")),
        Definition::Relative(p) => assert!(RepoPath::parse(p.as_str()).is_ok()),
        _ => {}
    }
});
