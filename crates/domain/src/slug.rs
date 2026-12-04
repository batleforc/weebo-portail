//! `owner/repository` on a forge (threat T8). [`Slug::parse`] is the only
//! constructor: a slug never carries a host, a path, a query or an escape,
//! so the URL built from it stays on the configured forge.

use std::fmt;

/// Longest owner or repository name accepted.
const MAX_PART: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slug {
    owner: String,
    repo: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlugError;

impl fmt::Display for SlugError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not an owner/repository slug")
    }
}

impl std::error::Error for SlugError {}

fn part(s: &str) -> Option<String> {
    let first = s.chars().next()?;
    let ok = s.len() <= MAX_PART
        && first.is_ascii_alphanumeric()
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then(|| s.to_owned())
}

impl Slug {
    /// `owner/repo`, both `[A-Za-z0-9][A-Za-z0-9_.-]*`, no `..`.
    pub fn parse(s: &str) -> Result<Self, SlugError> {
        let (owner, repo) = s.split_once('/').ok_or(SlugError)?;
        Ok(Self {
            owner: part(owner).ok_or(SlugError)?,
            repo: part(repo).ok_or(SlugError)?,
        })
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn repo(&self) -> &str {
        &self.repo
    }
}

/// A branch name safe in a path: `[A-Za-z0-9._/-]`, no `..`, no leading
/// `/` (the forge's own answer is not trusted to build a URL either).
pub fn branch_ok(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 255
        && !b.starts_with('/')
        && !b.contains("..")
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// A tag name (RFC 0017 decision 12): `^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$`,
/// so never `/`, `%`, nor a segment `.` or `..` (threat T9); and no `..`,
/// which git refuses in a ref name anyway (as [`branch_ok`]).
pub fn tag_ok(t: &str) -> bool {
    t.len() <= 128
        && !t.contains("..")
        && t.bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

impl fmt::Display for Slug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.repo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_slug_parses() {
        let s = Slug::parse("batleforc-org/WeeboDevImage").unwrap();
        assert_eq!((s.owner(), s.repo()), ("batleforc-org", "WeeboDevImage"));
        assert_eq!(s.to_string(), "batleforc-org/WeeboDevImage");
        assert!(Slug::parse("a/b.git").is_ok());
    }

    /// T8: nothing that could move the request off the configured host or
    /// path is a slug.
    #[test]
    fn traversal_queries_hosts_and_escapes_are_refused() {
        for bad in [
            "../x",
            "a/..",
            "a/../b",
            "a/b/c",
            "a/b?x",
            "a/b#x",
            "a/b%2F",
            "evil.com:443/x",
            "user@evil.com/x",
            "https://evil.com/x",
            "//evil.com",
            "/x",
            "a/",
            "/",
            "",
            "a/b c",
            "a/.hidden",
            "a/-x",
            "a\\b/c",
            "a/b\n",
        ] {
            assert!(Slug::parse(bad).is_err(), "{bad:?}");
        }
        assert!(Slug::parse(&format!("a/{}", "x".repeat(101))).is_err());
    }
}
