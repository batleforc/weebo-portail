//! RFC 0017 §4.2, « Changelog »: the sections of a `CHANGELOG.md` and the
//! body of a forge release, reduced to text (decision 13, threat T1). Pure,
//! bounded; fuzzed by `changelog_sections`.
//!
//! A level-2 title (`## …`) opens a section; cocogitto's `- - -` is
//! dropped. Only `[text](url)` → `text`, `**`, `__` and a title's `#` are
//! touched; then only `\n` stays of the control characters, and format
//! characters (Unicode `Cf`, U+2028, U+2029) go.

use std::collections::BTreeSet;

use catalog_api::{ChangeSection, MAX_PENDING, MAX_SECTION_BODY, MAX_SECTION_TITLE};

use crate::operations::is_format;

/// Bytes of a file analysed (RFC 0017 §4.2, T6).
pub const MAX_ANALYSED: usize = 256 * 1024;
const ELLIPSIS: &str = "…";

/// The sections of a changelog, in the file's order (newest first).
/// `None`: not text (a NUL byte, or not UTF-8 within the bytes analysed).
pub fn sections(bytes: &[u8]) -> Option<Vec<ChangeSection>> {
    let head = bytes.get(..MAX_ANALYSED).unwrap_or(bytes);
    let text = match std::str::from_utf8(head) {
        Ok(t) => t,
        // Cut inside a character by the bound: valid up to it.
        Err(e) if e.error_len().is_none() => {
            std::str::from_utf8(head.get(..e.valid_up_to())?).ok()?
        }
        Err(_) => return None,
    };
    if text.contains('\0') {
        return None;
    }
    let text = text.replace("\r\n", "\n");
    let mut out = Vec::new();
    let mut current: Option<(&str, String)> = None;
    for line in text.split('\n') {
        if let Some(title) = level2(line) {
            out.extend(current.take().map(|(t, b)| section(t, &b)));
            current = Some((title, String::new()));
        } else if let Some((_, body)) = current.as_mut()
            && line.trim() != "- - -"
        {
            body.push_str(line);
            body.push('\n');
        }
    }
    out.extend(current.map(|(t, b)| section(t, &b)));
    Some(out)
}

/// The body of a forge release, as the section of `tag`.
pub fn release(tag: &str, body: &str) -> ChangeSection {
    let end = body.floor_char_boundary(MAX_ANALYSED);
    ChangeSection {
        title: title(tag),
        body: bound(clean(body.get(..end).unwrap_or_default())),
    }
}

/// The deployed section: path 2, the first whose title names `tag`; path 1
/// (`None`), or no such title, the first.
pub fn deployed<'a>(sections: &'a [ChangeSection], tag: Option<&str>) -> Option<&'a ChangeSection> {
    tag.and_then(|t| sections.iter().find(|s| names(&s.title, t)))
        .or(sections.first())
}

/// The sections of `head` whose title is absent at the deployed commit,
/// newest first, 5 at most; `true` when more were pending.
pub fn pending(head: &[ChangeSection], deployed: &[ChangeSection]) -> (Vec<ChangeSection>, bool) {
    let known: BTreeSet<&str> = deployed.iter().map(|s| s.title.as_str()).collect();
    let mut new = head.iter().filter(|s| !known.contains(s.title.as_str()));
    let kept = new.by_ref().take(MAX_PENDING).cloned().collect();
    (kept, new.next().is_some())
}

/// `## title` (not `###`): the title, trimmed.
fn level2(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("##")?;
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then(|| rest.trim())
}

/// `title` names `tag`, with or without its `v`, as a whole version:
/// `v0.1.1` is not in `v0.1.10` nor in `v0.1.1-rc.1`.
fn names(title: &str, tag: &str) -> bool {
    let bare = tag.strip_prefix('v').unwrap_or(tag);
    !bare.is_empty()
        && title.match_indices(bare).any(|(at, _)| {
            let before = title.get(..at).and_then(|s| s.chars().next_back());
            let after = title
                .get(at.saturating_add(bare.len())..)
                .and_then(|s| s.chars().next());
            !before.is_some_and(|c| c.is_ascii_digit() || c == '.')
                && !after.is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '+'))
        })
}

fn title(raw: &str) -> String {
    clean(raw)
        .chars()
        .take(MAX_SECTION_TITLE)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn section(raw_title: &str, raw_body: &str) -> ChangeSection {
    ChangeSection {
        title: title(raw_title),
        body: bound(clean(raw_body)),
    }
}

/// Decision 13, then T1: links to their text, `**` and `__` and a title's
/// `#` removed, nothing else interpreted; `\n` the only control kept.
/// Controls go first: what they hid cannot rebuild a mark afterwards.
pub fn clean(raw: &str) -> String {
    let plain: String = raw
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| {
            *c == '\n' || !(c.is_control() || is_format(*c) || matches!(c, '\u{2028}' | '\u{2029}'))
        })
        .collect();
    let lines: Vec<String> = plain
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let rest = trimmed.trim_start_matches('#');
            let hashes = trimmed.len().saturating_sub(rest.len());
            let line = if (1..=6).contains(&hashes) && (rest.is_empty() || rest.starts_with(' ')) {
                rest.trim_start()
            } else {
                line
            };
            unlink(line).replace("**", "").replace("__", "")
        })
        .collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

/// `[text](url)` → `text`, in one forward scan (a line of `[` stays
/// linear); the URL is dropped, never kept nor followed.
fn unlink(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        out.push_str(rest.get(..open).unwrap_or_default());
        rest = rest.get(open..).unwrap_or_default();
        let Some(close) = rest.find(']') else {
            break;
        };
        let text = rest.get(1..close).unwrap_or_default();
        // A later `[` opens the link, if any: keep up to it.
        if let Some(inner) = text.rfind('[') {
            let at = inner.saturating_add(1);
            out.push_str(rest.get(..at).unwrap_or_default());
            rest = rest.get(at..).unwrap_or_default();
            continue;
        }
        let after = rest.get(close.saturating_add(1)..).unwrap_or_default();
        match after.strip_prefix('(').map(|u| (u, u.find(')'))) {
            Some((url, Some(end))) => {
                out.push_str(text);
                rest = url.get(end.saturating_add(1)..).unwrap_or_default();
            }
            // An unclosed URL: no link anywhere after.
            Some((_, None)) => break,
            None => {
                out.push_str(rest.get(..=close).unwrap_or_default());
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// At most [`MAX_SECTION_BODY`] bytes: cut at a line's end on a character
/// boundary, « … » appended.
fn bound(mut body: String) -> String {
    if body.len() <= MAX_SECTION_BODY {
        return body;
    }
    let cut = body.floor_char_boundary(MAX_SECTION_BODY.saturating_sub(ELLIPSIS.len()));
    let cut = body
        .get(..cut)
        .and_then(|b| b.rfind('\n'))
        .map_or(cut, |n| n.saturating_add(1));
    body.truncate(cut);
    body.push_str(ELLIPSIS);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    const COCOGITTO: &str = "# Changelog\nAll notable changes to this project will be documented in this file. See [conventional commits](https://www.conventionalcommits.org/) for commit guidelines.\n\n- - -\n## [v0.7.0](https://github.com/batleforc/weebo-portail/compare/8c55baf..v0.7.0) - 2026-11-30\n#### Features\n- (**auth**) come back to the asked page after signing in (RFC 0015 phase 3) - ([dc14ccc](https://github.com/batleforc/weebo-portail/commit/dc14ccc)) - Max Batleforc, Claude Opus 5.5\n\n- - -\n\n## [v0.6.0](https://github.com/batleforc/weebo-portail/compare/1e313a5..v0.6.0) - 2026-11-30\n#### Features\n- (**catalog**) technologies found in the tree, package.json read (RFC 0014 phase 3) - ([1e313a5](https://github.com/batleforc/weebo-portail/commit/1e313a5)) - Max Batleforc, Claude Opus 5.5\n\n- - -\n";

    fn titles(s: &[ChangeSection]) -> Vec<&str> {
        s.iter().map(|s| s.title.as_str()).collect()
    }

    fn sec(title: &str) -> ChangeSection {
        ChangeSection {
            title: title.into(),
            body: String::new(),
        }
    }

    #[test]
    fn cocogitto_sections_are_read_as_text() {
        let s = sections(COCOGITTO.as_bytes()).unwrap();
        assert_eq!(
            titles(&s),
            ["v0.7.0 - 2026-11-30", "v0.6.0 - 2026-11-30"],
            "the intro before the first ## is no section"
        );
        assert_eq!(
            s[0].body,
            "Features\n- (auth) come back to the asked page after signing in (RFC 0015 phase 3) - (dc14ccc) - Max Batleforc, Claude Opus 5.5"
        );
        assert!(!s[1].body.contains("- - -"));
    }

    #[test]
    fn keep_a_changelog_and_unreleased() {
        let text = "# Changelog\n\n## [Unreleased]\n### Added\n- a thing\n\n## [1.1.0] - 2026-01-02\n### Fixed\n- __bold__ fix\n\n[Unreleased]: https://x/compare/v1.1.0...HEAD\n[1.1.0]: https://x/compare/v1.0.0...v1.1.0\n";
        let s = sections(text.as_bytes()).unwrap();
        assert_eq!(titles(&s), ["[Unreleased]", "[1.1.0] - 2026-01-02"]);
        assert_eq!(s[0].body, "Added\n- a thing");
        assert!(s[1].body.starts_with("Fixed\n- bold fix"));
        assert_eq!(deployed(&s, Some("v1.1.0")).unwrap().title, s[1].title);
        let (p, more) = pending(&s, &s[1..]);
        assert_eq!((titles(&p), more), (vec!["[Unreleased]"], false));
    }

    /// Path 2: the section naming the tag, as a whole version; else the
    /// first. Path 1: always the first.
    #[test]
    fn the_deployed_section_names_the_tag() {
        let s = [
            sec("v0.1.10 - 2026"),
            sec("v0.1.1-rc.1"),
            sec("v0.1.1 - 2026"),
            sec("10.1.1"),
        ];
        assert_eq!(deployed(&s, Some("v0.1.1")).unwrap().title, "v0.1.1 - 2026");
        assert_eq!(
            deployed(&s, Some("0.1.10")).unwrap().title,
            "v0.1.10 - 2026"
        );
        assert_eq!(
            deployed(&s, Some("v9.9.9")).unwrap().title,
            "v0.1.10 - 2026"
        );
        assert_eq!(deployed(&s, None).unwrap().title, "v0.1.10 - 2026");
        assert_eq!(deployed(&[], Some("v1")), None);
    }

    /// Pending: absent at the deployed commit, newest first, 5 at most;
    /// a duplicated title known at the deployed commit is never pending.
    #[test]
    fn pending_is_ordered_capped_and_skips_known_titles() {
        let head: Vec<ChangeSection> =
            ["Unreleased", "v8", "v7", "v6", "v5", "v4", "v3", "v2", "v2"]
                .iter()
                .map(|t| sec(t))
                .collect();
        let at = [sec("v3"), sec("v2")];
        let (p, more) = pending(&head, &at);
        assert_eq!(titles(&p), ["Unreleased", "v8", "v7", "v6", "v5"]);
        assert!(more);
        let (p, more) = pending(&head[4..], &at);
        assert_eq!((titles(&p), more), (vec!["v5", "v4"], false));
    }

    /// T1: `<script>` stays text, links lose their URL, nothing else
    /// becomes markup.
    #[test]
    fn changelog_is_text() {
        let s = sections(
            b"## [v1](https://evil.example) <script>alert(1)</script>\n- see [the doc](javascript:void) and ![img](x.png) [not a link] (x)\n- `code` *em* <b>b</b>\n",
        )
        .unwrap();
        assert_eq!(s[0].title, "v1 <script>alert(1)</script>");
        assert_eq!(
            s[0].body,
            "- see the doc and !img [not a link] (x)\n- `code` *em* <b>b</b>"
        );
        assert!(!s[0].body.contains("http") && !s[0].body.contains("javascript"));
        // Nested brackets: the inner pair is the link.
        assert_eq!(clean("[a [b](u) c](v)"), "[a b c](v)");
        assert_eq!(clean("[x](no end"), "[x](no end");
    }

    /// T1: lines kept, ANSI's ESC, `\r`, bidi, zero widths and line
    /// separators gone; `- - -` dropped.
    #[test]
    fn changelog_keeps_lines_drops_ansi_and_separators() {
        let raw = "## v1\r\n- \u{1b}[31mred\u{1b}[0m\r\n- - -\r\n- a\u{202e}b\u{200b}c\u{2028}d\u{2029}e\u{7}\r\n- *\u{200b}*x*\u{200b}*\n";
        let s = sections(raw.as_bytes()).unwrap();
        assert_eq!(s[0].body, "- [31mred[0m\n- abcde\n- x");
        assert!(
            s[0].body
                .chars()
                .all(|c| c == '\n' || !(c.is_control() || is_format(c)))
        );
        assert_eq!(sections(b"## a\0b\n"), None, "binary");
        assert_eq!(sections(&[b'#', b'#', b' ', 0xff, 0xfe]), None, "not UTF-8");
    }

    /// T1, T6: a title of 128 characters, a body of 2 KiB cut at a line's
    /// end with « … », 256 KiB analysed, a character never split.
    #[test]
    fn changelog_is_bounded() {
        let long = "é".repeat(300);
        let body: String = (0..2000).map(|i| format!("- line {i} ✓\n")).collect();
        let s = sections(format!("## {long}\n{body}").as_bytes()).unwrap();
        assert_eq!(s[0].title.chars().count(), MAX_SECTION_TITLE);
        assert!(s[0].body.len() <= MAX_SECTION_BODY);
        assert!(s[0].body.ends_with("✓\n…"), "cut at a line's end");
        let one_line = format!("## t\n{}", "é".repeat(5000));
        let s = sections(one_line.as_bytes()).unwrap();
        assert!(s[0].body.len() <= MAX_SECTION_BODY && s[0].body.ends_with('…'));

        let mut big = format!("## first\n{}", "x\n".repeat(MAX_ANALYSED / 2));
        big.push_str("## beyond\n");
        let s = sections(big.as_bytes()).unwrap();
        assert_eq!(titles(&s), ["first"], "past 256 KiB, nothing read");
        // A character cut by the bound is no « not UTF-8 ».
        let cut = format!("## a\n{}é", "x".repeat(MAX_ANALYSED - 6));
        assert!(sections(cut.as_bytes()).is_some());

        let r = release("v1.0.0", &format!("**Hi** [x](y)\n{body}"));
        assert_eq!(r.title, "v1.0.0");
        assert!(r.body.starts_with("Hi x\n") && r.body.len() <= MAX_SECTION_BODY);
    }

    /// Duplicate titles are kept as written; three `#` is a body line.
    #[test]
    fn duplicate_titles_and_deeper_headings() {
        let s = sections(b"## v1\n### Added\n## v1\nagain\n##nospace\n").unwrap();
        assert_eq!(titles(&s), ["v1", "v1"]);
        assert_eq!(s[0].body, "Added");
        assert_eq!(s[1].body, "again\n##nospace");
    }
}
