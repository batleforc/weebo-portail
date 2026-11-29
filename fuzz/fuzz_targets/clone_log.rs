//! RFC 0009 phase 4: a clone log is untrusted input (threats T2, T7). For
//! any bytes around an address carrying a credential, the masked log never
//! holds the credential, stays within its bound, masking it again changes
//! nothing, and the diagnostic never panics.
#![no_main]

use catalog_api::clone_log::{MAX_BYTES, RawLog, diagnose, mask};
use libfuzzer_sys::fuzz_target;

const MARK: &str = "Zq9CREDENTIALq9Z";

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let mid = (0..=text.len() / 2)
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    let (before, after) = text.split_at(mid);
    if before.contains(MARK) || after.contains(MARK) {
        return;
    }
    let planted = format!("{before}https://user:{MARK}@host/repo{after}");
    let masked = mask(&planted);
    assert!(!masked.contains(MARK));
    assert_eq!(mask(&masked), masked);
    let _ = diagnose(&masked);

    let log = RawLog::new(data.to_vec()).mask(200);
    let _ = log.diagnostic();
    let out = log.into_text();
    assert!(out.lines().count() <= 200);
    // Lossy decoding triples an invalid byte at most; masking adds 3 bytes
    // per `://…@` word, at least 4 bytes long.
    assert!(out.len() <= MAX_BYTES * 4);
});
