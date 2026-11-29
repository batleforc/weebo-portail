//! T7 (RFC 0008 §7.1): whatever a forge answers about a commit's statuses,
//! the parsers return within their bounds, never panic, keep a name that is
//! bounded text, and a link on the forge's host only.
#![no_main]

use catalog_domain::build::{MAX_BYTES, StatusBody, parse_answers};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((kind, body)) = data.split_first() else {
        return;
    };
    let body = body.to_vec();
    let answer = match kind % 3 {
        0 => StatusBody::Combined(body),
        1 => StatusBody::CheckRuns(body),
        _ => StatusBody::Gitlab(body),
    };
    if let Ok(statuses) = parse_answers(&[answer], "git.weebo.poc") {
        assert!(data.len() <= MAX_BYTES + 1);
        assert!(statuses.len() <= catalog_api::MAX_STATUSES);
        for s in &statuses {
            assert!(!s.name.is_empty() && s.name.chars().count() <= 128);
            assert!(!s.name.chars().any(char::is_control));
            assert!(s.link.as_deref().is_none_or(|l| {
                l.strip_prefix("https://")
                    .and_then(|r| r.split(['/', '?', '#']).next())
                    .is_some_and(|host| host.eq_ignore_ascii_case("git.weebo.poc"))
            }));
        }
    }
});
