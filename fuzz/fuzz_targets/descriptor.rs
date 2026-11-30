//! T7: whatever a repository serves as `catalog-info.yaml`, the parser
//! returns, within its bounds, and never panics; whatever a team writes as
//! a slug, a parsed slug renders back to itself.
#![no_main]

use catalog_domain::descriptor::{self, MAX_BYTES};
use catalog_domain::slug::Slug;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    match descriptor::parse(data) {
        Ok(p) => {
            assert!(data.len() <= MAX_BYTES);
            assert!(p.hints.locations.len() <= descriptor::MAX_HINTS);
            assert!(p.hints.locations.iter().all(|l| Slug::parse(&l.slug).is_ok()));
            // RFC 0014 T6: 32 relations, each part a bounded Backstage word.
            let word = |s: &str| {
                (1..=63).contains(&s.len())
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            };
            assert!(p.hints.relations.len() <= catalog_api::MAX_RELATIONS);
            assert!(p.hints.relations.iter().all(|r| word(&r.name) && r.team.as_deref().is_none_or(word)));
            if let Some(d) = p.descriptor {
                assert!(d.title.chars().count() <= 253);
                assert!(d.name.as_deref().is_none_or(|n| n.len() <= 63));
                assert!(d.tags.len() <= 32);
                assert!(d.links.iter().all(|l| l.url.starts_with("https://")));
            }
        }
        Err(_) => {}
    }
    if let Ok(text) = std::str::from_utf8(data)
        && let Ok(slug) = Slug::parse(text)
    {
        assert_eq!(Slug::parse(&slug.to_string()).ok(), Some(slug));
        assert!(!text.contains("..") && !text.contains(':') && !text.contains('?'));
    }
});
