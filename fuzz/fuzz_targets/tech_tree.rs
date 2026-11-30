//! T3 (RFC 0014 §7.1): whatever tree a forge answers (one entry per line,
//! `mode type path`), the selection holds at most 16 files, each a
//! `RepoPath` three folders deep at most, outside the excluded folders,
//! named exactly, and never a link.
#![no_main]

use catalog_domain::interfaces::RepoPath;
use catalog_domain::technologies::tree::{self, MAX_DEPTH, MAX_TECH_FILES, TreeEntry};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let entries: Vec<TreeEntry> = text
        .lines()
        .filter_map(|l| {
            let mut w = l.splitn(3, ' ');
            Some(TreeEntry {
                mode: w.next()?.to_owned(),
                kind: w.next()?.to_owned(),
                path: w.next()?.to_owned(),
            })
        })
        .collect();
    let s = tree::filter(&entries);
    assert!(s.files.len() <= MAX_TECH_FILES && s.files.len() <= s.candidates);
    for (path, file) in &s.files {
        let p = path.as_str();
        assert_eq!(RepoPath::parse(p).as_ref(), Ok(path));
        assert!(p.split('/').count() <= MAX_DEPTH + 1);
        assert!(p.ends_with(file.path()));
        assert!(p.split('/').rev().skip(1).all(|d| !d.starts_with('.') && d != "node_modules"));
        // `RepoPath` drops a leading `./`; a path may repeat with another mode.
        assert!(entries.iter().any(|e| {
            (e.path == p || e.path.strip_prefix("./") == Some(p))
                && e.kind == "blob"
                && (e.mode == "100644" || e.mode == "100755")
        }));
    }
});
