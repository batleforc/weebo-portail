//! T1, T6 (RFC 0017 §7.1): whatever a repository serves as a
//! `CHANGELOG.md` or a release, its sections are bounded text: only `\n`
//! of the control characters, no format character, titles of 128
//! characters, bodies of `MAX_SECTION_BODY` bytes; never a panic.
#![no_main]

use catalog_api::{ChangeSection, MAX_PENDING, MAX_SECTION_BODY, MAX_SECTION_TITLE};
use catalog_domain::changes;
use catalog_domain::operations::is_format;
use libfuzzer_sys::fuzz_target;

fn check(s: &ChangeSection) {
    assert!(s.title.chars().count() <= MAX_SECTION_TITLE);
    assert!(s.body.len() <= MAX_SECTION_BODY);
    for c in s.title.chars().chain(s.body.chars()) {
        assert!(c == '\n' || !(c.is_control() || is_format(c)));
        assert!(!matches!(c, '\u{2028}' | '\u{2029}'));
    }
    assert!(!s.title.contains('\n'));
    assert!(!s.body.contains("**") && !s.body.contains("__"));
}

fuzz_target!(|data: &[u8]| {
    if let Some(sections) = changes::sections(data) {
        sections.iter().for_each(check);
        let (pending, _) = changes::pending(&sections, &sections[sections.len() / 2..]);
        assert!(pending.len() <= MAX_PENDING);
        let _ = changes::deployed(&sections, Some("v1.0.0"));
    }
    if let Ok(text) = std::str::from_utf8(data) {
        check(&changes::release("v1.0.0", text));
    }
});
