//! « Vérifier le clone » (RFC 0009 phase 4), without I/O: the end of the
//! clone container's log is untrusted input (threats T2, T3, T6, T7).
//! Bounded ([`MAX_BYTES`], a number of lines), the credentials of every
//! address masked ([`mask`]) **before** anything else, then searched for a
//! named failure ([`diagnose`]). Here rather than in the portal so that the
//! fuzz target builds without the portal's HTTP stack.
//!
//! A log as read is never formatted nor serialised (T3): neither type below
//! implements `Debug`, `Display` or `Serialize`.
//!
//! ```compile_fail
//! let log = catalog_api::clone_log::RawLog::new(Vec::new());
//! println!("{:?}", log);
//! ```
//!
//! ```compile_fail
//! let log = catalog_api::clone_log::RawLog::new(Vec::new()).mask(200);
//! println!("{:?}", log);
//! ```

/// The most bytes read of a log (T7); asked of the apiserver as
/// `limitBytes`, and cut again here whatever it sends.
pub const MAX_BYTES: usize = 64 * 1024;
/// The DevWorkspace Operator's clone container, an init container (RFC 0009
/// [R7], `ProjectClonerContainerName`).
pub const CLONE_CONTAINER: &str = "project-clone";
/// The label of a workspace's pods (RFC 0009 [R7], `DevWorkspaceIDLabel`).
pub const WORKSPACE_ID_LABEL: &str = "controller.devfile.io/devworkspace_id";
/// What replaces the user part of an address.
pub const MASK: &str = "***";

/// The named failures of a clone log: a name and the literal (lower case)
/// that recognises it in the masked text. The sentence and the gesture are
/// the page's (RFC 0009 §11). Hypothesis (RFC 0009 §15.2): git's « No space
/// left on device », expected, not observed.
const DIAGNOSTICS: &[(&str, &str)] = &[("clone-volume-full", "no space left on device")];

/// A log as the apiserver sent it, cut to [`MAX_BYTES`]. Only [`Self::mask`]
/// gets anything out of it.
pub struct RawLog(Vec<u8>);

impl RawLog {
    /// Past [`MAX_BYTES`], the bytes are cut and the last, partial line is
    /// dropped: half an address could keep its credentials out of [`mask`].
    pub fn new(mut bytes: Vec<u8>) -> Self {
        if bytes.len() > MAX_BYTES {
            bytes.truncate(MAX_BYTES);
            let end = bytes.iter().rposition(|b| *b == b'\n').unwrap_or(0);
            bytes.truncate(end);
        }
        Self(bytes)
    }

    /// The last `lines` lines, credentials masked.
    pub fn mask(self, lines: usize) -> MaskedLog {
        let text = String::from_utf8_lossy(&self.0);
        let all: Vec<&str> = text.lines().collect();
        let tail = all
            .get(all.len().saturating_sub(lines)..)
            .unwrap_or_default();
        MaskedLog(mask(&tail.join("\n")))
    }
}

/// A log whose addresses carry no credentials: what may leave the portal,
/// in the response only.
pub struct MaskedLog(String);

impl MaskedLog {
    /// The first named failure found, `None` when none is known.
    pub fn diagnostic(&self) -> Option<&'static str> {
        diagnose(&self.0)
    }

    pub fn into_text(self) -> String {
        self.0
    }
}

/// Masks the user part of every address (`https://user:token@host` →
/// `https://***@host`, `https://token@host` too). Per whitespace-separated
/// word, everything between its first `://` and its last `@` becomes
/// [`MASK`]: an address hidden inside another, or a password holding an
/// `@`, is masked with it. A word that merely looks like one is masked too:
/// too much is better than a token on screen.
pub fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let word_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (word, after) = rest.split_at(word_end);
        out.push_str(&mask_word(word));
        let space_end = after
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(after.len());
        let (space, next) = after.split_at(space_end);
        out.push_str(space);
        rest = next;
    }
    out
}

fn mask_word(word: &str) -> std::borrow::Cow<'_, str> {
    let Some((scheme, authority)) = word.split_once("://") else {
        return word.into();
    };
    match authority.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://{MASK}@{host}").into(),
        None => word.into(),
    }
}

/// The first named failure in a **masked** text.
pub fn diagnose(masked: &str) -> Option<&'static str> {
    let lower = masked.to_lowercase();
    DIAGNOSTICS
        .iter()
        .find(|(_, literal)| lower.contains(literal))
        .map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A credential built at run time: no secret-looking literal in the tree.
    fn secret() -> String {
        ["s3", "cr", "et"].concat()
    }

    #[test]
    fn credentials_of_an_address_are_masked() {
        let s = secret();
        let cases = [
            (
                format!("https://user:{s}@host/repo"),
                "https://***@host/repo",
            ),
            (
                format!("https://{s}@github.com/o/r"),
                "https://***@github.com/o/r",
            ),
            (
                format!("'https://u:{s}@h/x': 403"),
                "'https://***@h/x': 403",
            ),
            (format!("https://u:p@{s}@h/x"), "https://***@h/x"),
            (
                "https://github.com/o/r".to_owned(),
                "https://github.com/o/r",
            ),
            ("no address here".to_owned(), "no address here"),
        ];
        for (input, want) in cases {
            assert_eq!(mask(&input), want, "{input}");
        }
        let two = format!("from https://a:{s}@h1/r to\thttps://b:{s}@h2/r\n");
        assert_eq!(mask(&two), "from https://***@h1/r to\thttps://***@h2/r\n");
        // An address inside another word, or behind a fake one.
        let hidden = format!("x=https://h/@y,z=https://u:{s}@h2");
        assert!(!mask(&hidden).contains(&s));
        let nested = format!("https://a@b://c:{s}@e");
        assert!(!mask(&nested).contains(&s));
    }

    #[test]
    fn masking_is_idempotent_and_keeps_the_lines() {
        let text = format!("one\nhttps://u:{}@h/r\n\nthree", secret());
        let once = mask(&text);
        assert_eq!(mask(&once), once);
        assert_eq!(once.lines().count(), text.lines().count());
    }

    #[test]
    fn a_full_volume_is_recognised_after_masking() {
        let log = RawLog::new(include_bytes!("../tests/fixtures/clone-volume-full.log").to_vec())
            .mask(200);
        assert_eq!(log.diagnostic(), Some("clone-volume-full"));
        assert_eq!(diagnose("Cloning into '/projects/x'...\ndone."), None);
        assert_eq!(
            diagnose("FATAL: NO SPACE LEFT ON DEVICE"),
            Some("clone-volume-full")
        );
    }

    #[test]
    fn t7_a_huge_log_is_cut_and_its_partial_line_dropped() {
        let mut big = b"line\n".repeat(MAX_BYTES / 5);
        big.extend(format!("https://u:{}@h/r", secret()).into_bytes());
        big.extend(vec![b'x'; 10 * 1024 * 1024]);
        let raw = RawLog::new(big);
        assert!(raw.0.len() <= MAX_BYTES);
        let text = raw.mask(usize::MAX).into_text();
        assert!(!text.contains(&secret()));
        assert!(text.ends_with("line"));
    }

    #[test]
    fn only_the_last_lines_are_kept() {
        let raw = RawLog::new(b"a\nb\nc\nd\n".to_vec());
        assert_eq!(raw.mask(2).into_text(), "c\nd");
        assert_eq!(RawLog::new(Vec::new()).mask(2).into_text(), "");
        assert_eq!(
            RawLog::new(vec![0xff, b'\n', b'o']).mask(5).into_text(),
            "\u{fffd}\no"
        );
    }
}
