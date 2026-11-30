//! The technologies of a project (RFC 0008 §4.2, §6.3, phase 2): what its
//! `mise.lock`, `mise.toml` / `.mise.toml`, `Containerfile` / `Dockerfile`,
//! `package.json` (RFC 0014 phase 3, at the root or up to three folders
//! down, see [`tree`]) and the `endoflife.date/products` annotation say,
//! and the two checks of the Code tab drawn from them, `runtime-pinned`
//! and `runtime-eol`.
//!
//! Every file is written by a contributor (threat T6): 64 KiB at most,
//! parsed into strict types, every kept string bounded, never a panic. Each
//! parser has its cargo-fuzz target (`fuzz/fuzz_targets/`).

use catalog_api::{Check, CheckValue, MAX_TECHNOLOGIES, Support, TechSource, Technology};
use jiff::civil::Date;

pub mod eol;
pub mod tree;

pub use eol::{EolError, EolRelease};

/// Largest `mise.*` or `Containerfile` read (threat T6).
pub const MAX_FILE: usize = 64 * 1024;
const MAX_NAME: usize = 128;
const MAX_VERSION: usize = 64;
/// Most products the annotation may name.
pub const MAX_ANNOTATED: usize = 8;
/// `"<product>@<cycle>,…"` (RFC 0008 §4.2), read since 2025 on dev-cli [R2].
pub const ANNOTATION_EOL: &str = "endoflife.date/products";
pub const RUNTIME_EOL: &str = "runtime-eol";
pub const RUNTIME_PINNED: &str = "runtime-pinned";
/// Entries named in a check's message; the rest are counted.
const NAMED: usize = 8;

/// The files read, six exact names: a file is read only when its last
/// segment is one of them, never by a pattern (RFC 0014 §4.2, threat T3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TechFile {
    MiseToml,
    DotMiseToml,
    MiseLock,
    Containerfile,
    Dockerfile,
    PackageJson,
}

impl TechFile {
    pub const ALL: [Self; 6] = [
        Self::MiseLock,
        Self::MiseToml,
        Self::DotMiseToml,
        Self::Containerfile,
        Self::Dockerfile,
        Self::PackageJson,
    ];

    /// Its exact name, which is also its path at the root.
    pub const fn path(self) -> &'static str {
        match self {
            Self::MiseToml => "mise.toml",
            Self::DotMiseToml => ".mise.toml",
            Self::MiseLock => "mise.lock",
            Self::Containerfile => "Containerfile",
            Self::Dockerfile => "Dockerfile",
            Self::PackageJson => "package.json",
        }
    }

    /// The file a last segment names, compared exactly.
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.path() == name)
    }
}

/// Why a file is ignored (warning `FileUnreadable`). Names the rule, never
/// the content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileError {
    TooLarge,
    NotUtf8,
    Toml,
    Json,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(f, "larger than {MAX_FILE} bytes"),
            Self::NotUtf8 => write!(f, "not UTF-8"),
            Self::Toml => write!(f, "unreadable TOML"),
            Self::Json => write!(f, "unreadable JSON"),
        }
    }
}

/// A tool or an image and its version, before any judgement.
pub type Entry = (String, String);

/// The products of endoflife.date this catalog judges, and the mise tools
/// and Docker Hub images that stand for them. A closed table: only these
/// names ever reach the end-of-life source (RFC 0008 §9).
const PRODUCTS: &[(&str, &str)] = &[
    ("rust", "rust"),
    ("node", "nodejs"),
    ("nodejs", "nodejs"),
    ("python", "python"),
    ("go", "go"),
    ("golang", "go"),
    ("ruby", "ruby"),
    ("php", "php"),
];

/// The product a mise tool or an image name stands for.
pub fn product_of(name: &str) -> Option<&'static str> {
    let name = name.strip_prefix("core:").unwrap_or(name);
    PRODUCTS.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
}

fn known_product(p: &str) -> Option<&'static str> {
    PRODUCTS.iter().find(|(_, q)| *q == p).map(|(_, q)| *q)
}

fn text(bytes: &[u8]) -> Result<&str, FileError> {
    if bytes.len() > MAX_FILE {
        return Err(FileError::TooLarge);
    }
    std::str::from_utf8(bytes).map_err(|_| FileError::NotUtf8)
}

fn bounded(name: &str, version: &str) -> Option<Entry> {
    let ok =
        |s: &str, max| !s.is_empty() && s.chars().count() <= max && !s.contains(char::is_control);
    (ok(name, MAX_NAME) && ok(version, MAX_VERSION)).then(|| (name.to_owned(), version.to_owned()))
}

fn tools(text: &str) -> Result<toml::Table, FileError> {
    let table: toml::Table = toml::from_str(text).map_err(|_| FileError::Toml)?;
    Ok(match table.get("tools") {
        Some(toml::Value::Table(t)) => t.clone(),
        _ => toml::Table::new(),
    })
}

/// `mise.toml` `[tools]`: a string, an array (its first string is the
/// default), or a table with `version` [R4]. Other shapes are skipped.
pub fn parse_mise_toml(bytes: &[u8]) -> Result<Vec<Entry>, FileError> {
    let tools = tools(text(bytes)?)?;
    Ok(tools
        .iter()
        .filter_map(|(name, v)| {
            let version = match v {
                toml::Value::String(s) => Some(s.as_str()),
                toml::Value::Array(a) => a.first().and_then(toml::Value::as_str),
                toml::Value::Table(t) => t.get("version").and_then(toml::Value::as_str),
                _ => None,
            }?;
            // `pipx:x[extra]` is locked as `pipx:x`.
            let name = name.split('[').next().unwrap_or(name);
            bounded(name.strip_prefix("core:").unwrap_or(name), version.trim())
        })
        .take(MAX_TECHNOLOGIES)
        .collect())
}

/// `mise.lock`: `[[tools.<name>]]` and its `version` [R4][R1]; the first
/// entry of a tool is its version.
pub fn parse_mise_lock(bytes: &[u8]) -> Result<Vec<Entry>, FileError> {
    let tools = tools(text(bytes)?)?;
    Ok(tools
        .iter()
        .filter_map(|(name, v)| {
            let first = match v {
                toml::Value::Array(a) => a.first(),
                t @ toml::Value::Table(_) => Some(t),
                _ => None,
            }?;
            let version = first.get("version").and_then(toml::Value::as_str)?;
            bounded(name.strip_prefix("core:").unwrap_or(name), version.trim())
        })
        .take(MAX_TECHNOLOGIES)
        .collect())
}

/// The `FROM` lines of a `Containerfile` (RFC 0008 §6.3): the image and its
/// tag, for the images of a known language on Docker Hub only. A stage
/// alias, `scratch`, a variable, another registry, or a line not
/// understood is ignored [R1]. No tag is `latest`, as Docker reads it.
pub fn parse_containerfile(bytes: &[u8]) -> Result<Vec<Entry>, FileError> {
    let text = text(bytes)?;
    let mut aliases: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if !words.next().is_some_and(|w| w.eq_ignore_ascii_case("FROM")) {
            continue;
        }
        let mut words = words.skip_while(|w| w.starts_with("--"));
        let Some(image) = words.next() else {
            continue;
        };
        if let (Some(kw), Some(alias)) = (words.next(), words.next())
            && kw.eq_ignore_ascii_case("AS")
            && aliases.len() < MAX_TECHNOLOGIES
        {
            aliases.push(alias.to_lowercase());
        }
        if aliases.iter().any(|a| a.as_str() == image.to_lowercase()) && !image.contains([':', '/'])
        {
            continue;
        }
        if let Some(entry) = image_entry(image) {
            found.push(entry);
            if found.len() >= MAX_TECHNOLOGIES {
                break;
            }
        }
    }
    Ok(found)
}

/// `rust:1.98-slim-bookworm` → (`rust`, `1.98-slim-bookworm`); `None` for
/// what is not a known language on Docker Hub.
fn image_entry(image: &str) -> Option<Entry> {
    // A variable or a template (`@@BASE@@`) is not understood; a digest is.
    if image.contains(['$', '{']) || (image.contains('@') && !image.contains("@sha256:")) {
        return None;
    }
    let (image, digest) = image.split_once('@').unwrap_or((image, ""));
    // Pinned by its digest, with no tag: pinned, not judged.
    let untagged = if digest.is_empty() {
        "latest"
    } else {
        "digest"
    };
    let (path, tag) = match image.rsplit_once(':') {
        Some((p, t)) if !t.contains('/') => (p, t),
        _ => (image, untagged),
    };
    let path = path
        .strip_prefix("docker.io/")
        .or_else(|| path.strip_prefix("index.docker.io/"))
        .unwrap_or(path);
    let name = path.strip_prefix("library/").unwrap_or(path);
    if name.contains('/') || product_of(name).is_none() {
        return None;
    }
    bounded(name, tag)
}

/// `package.json` (RFC 0014 §6.1): two keys, nothing else. `packageManager`
/// (`pnpm@10.33.0+sha512.…` → `pnpm`, `10.33.0`: the `+…` suffix dropped
/// before the bound) and `engines.node`, as `node`, kept as written: an
/// exact version is judged, a range only listed (see [`collect`]).
pub fn parse_package_json(bytes: &[u8]) -> Result<Vec<Entry>, FileError> {
    let value: serde_json::Value =
        serde_json::from_str(text(bytes)?).map_err(|_| FileError::Json)?;
    let mut found = Vec::new();
    if let Some((name, version)) = value
        .get("packageManager")
        .and_then(serde_json::Value::as_str)
        .and_then(|pm| pm.split('+').next()?.trim().split_once('@'))
        && let Some(entry) = bounded(name, version)
    {
        found.push(entry);
    }
    if let Some(entry) = value
        .get("engines")
        .and_then(|e| e.get("node"))
        .and_then(serde_json::Value::as_str)
        .and_then(|v| bounded("node", v.trim()))
    {
        found.push(entry);
    }
    Ok(found)
}

/// A version that names one release (`20`, `20.11.1`, `v20.11.1`), not a
/// range: only those are judged when they come from a `package.json`.
fn exact(version: &str) -> bool {
    let v = version.strip_prefix('v').unwrap_or(version);
    !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// `rust@1.84, nodejs@20`: the products of the table only, 8 at most; a
/// malformed entry is dropped.
pub fn parse_annotation(value: &str) -> Vec<Entry> {
    value
        .split(',')
        .filter_map(|e| {
            let (product, cycle) = e.trim().split_once('@')?;
            let product = known_product(product.trim())?;
            let cycle = cycle.trim();
            let ok = !cycle.is_empty()
                && cycle.len() <= 32
                && cycle
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
            ok.then(|| (product.to_owned(), cycle.to_owned()))
        })
        .take(MAX_ANNOTATED)
        .collect()
}

/// One file read: where, which, and what it gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntries {
    /// Its path in the repository (`ui/package.json`, `mise.lock`).
    pub path: String,
    pub file: TechFile,
    pub entries: Vec<Entry>,
}

impl FileEntries {
    /// Its folder, `""` at the root.
    fn dir(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(d, _)| d)
    }
}

/// What the files of one commit gave (RFC 0014 §6.1): the entries of each
/// readable file, in reading order (the root first), the files that could
/// not be read, and what the selection left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub read: Vec<FileEntries>,
    /// `ui/package.json: larger than 65536 bytes`, ...
    pub unreadable: Vec<String>,
    /// The tree was too large to list: the root only (`TreeTruncated`).
    pub tree_truncated: bool,
    /// Candidate files in the tree, when more than were read
    /// (`TechFilesTruncated`).
    pub candidates: Option<usize>,
}

impl Files {
    /// Adds what the file at `path` holds (`None`: absent).
    pub fn add(&mut self, path: &str, file: TechFile, bytes: Option<&[u8]>) {
        let Some(bytes) = bytes else { return };
        let parsed = match file {
            TechFile::MiseLock => parse_mise_lock(bytes),
            TechFile::MiseToml | TechFile::DotMiseToml => parse_mise_toml(bytes),
            TechFile::Containerfile | TechFile::Dockerfile => parse_containerfile(bytes),
            TechFile::PackageJson => parse_package_json(bytes),
        };
        match parsed {
            Ok(entries) => self.read.push(FileEntries {
                path: path.to_owned(),
                file,
                entries,
            }),
            Err(e) => self.unreadable.push(format!("{path}: {e}")),
        }
    }

    /// A root file: its name is its path.
    pub fn add_root(&mut self, file: TechFile, bytes: Option<&[u8]>) {
        self.add(file.path(), file, bytes);
    }

    pub fn too_large(&mut self, path: &str) {
        self.unreadable
            .push(format!("{path}: {}", FileError::TooLarge));
    }
}

fn tech(name: &str, version: &str, source: TechSource) -> Technology {
    Technology {
        name: name.to_owned(),
        version: version.to_owned(),
        source,
        product: product_of(name).map(str::to_owned),
        support: None,
        eol_from: None,
        path: None,
    }
}

const fn source_of(file: TechFile) -> TechSource {
    match file {
        TechFile::MiseLock => TechSource::MiseLock,
        TechFile::MiseToml | TechFile::DotMiseToml => TechSource::MiseToml,
        TechFile::Containerfile => TechSource::Containerfile,
        TechFile::Dockerfile => TechSource::Dockerfile,
        TechFile::PackageJson => TechSource::PackageJson,
    }
}

/// The technologies of a project (RFC 0008 §4.2, RFC 0014 §6.1): the
/// annotation first, which wins for the products it names (their other
/// entries are listed, not judged) and is never cut; then folder by
/// folder in reading order, the root first: `mise.lock` at its exact
/// versions, the tools of that folder's `mise.toml` it does not hold, the
/// images, `package.json`. A range from a `package.json` is listed, not
/// judged. 64 at most.
pub fn collect(files: &Files, annotation: &[Entry]) -> Vec<Technology> {
    let mut out: Vec<Technology> = annotation
        .iter()
        .map(|(product, cycle)| Technology {
            product: Some(product.clone()),
            ..tech(product, cycle, TechSource::Descriptor)
        })
        .collect();
    let mut dirs: Vec<&str> = Vec::new();
    for f in &files.read {
        if !dirs.contains(&f.dir()) {
            dirs.push(f.dir());
        }
    }
    for dir in dirs {
        let here: Vec<&FileEntries> = files.read.iter().filter(|f| f.dir() == dir).collect();
        let locked: Vec<&str> = here
            .iter()
            .filter(|f| f.file == TechFile::MiseLock)
            .flat_map(|f| f.entries.iter().map(|(n, _)| n.as_str()))
            .collect();
        let mut kinds = here.clone();
        // The order of the files of a folder: lock, toml, images, package.
        kinds.sort_by_key(|f| source_of(f.file));
        let mut asked: Vec<&str> = Vec::new();
        for f in kinds {
            let source = source_of(f.file);
            for (n, v) in &f.entries {
                if source == TechSource::MiseToml {
                    // A tool `mise.lock` pins, or `mise.toml` and `.mise.toml` both ask: once.
                    if locked.contains(&n.as_str()) || asked.contains(&n.as_str()) {
                        continue;
                    }
                    asked.push(n);
                }
                let mut t = tech(n, v, source);
                t.path = (!dir.is_empty()).then(|| f.path.clone());
                if source == TechSource::PackageJson && !exact(v) {
                    t.product = None;
                }
                if annotation
                    .iter()
                    .any(|(p, _)| t.product.as_deref() == Some(p))
                {
                    t.product = None;
                }
                out.push(t);
            }
        }
    }
    out.truncate(MAX_TECHNOLOGIES);
    out
}

/// `rust latest (crates/x/Containerfile)`: the path when not at the root.
fn label(t: &Technology) -> String {
    format!(
        "{} {} ({})",
        t.name,
        t.version,
        t.path.as_deref().unwrap_or(t.source.file())
    )
}

fn message(items: &[String]) -> String {
    let mut m = items
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if let Some(more) = items.len().checked_sub(NAMED).filter(|n| *n > 0) {
        m.push_str(&format!(" (and {more} more)"));
    }
    m.chars().take(1024).collect()
}

/// `runtime-pinned` (RFC 0008 §4.2): to watch when a `mise.toml` tool asks
/// `latest` and `mise.lock` does not pin it, or an image is `latest`. No
/// technology read from a file, no check.
pub fn runtime_pinned(techs: &[Technology]) -> Option<Check> {
    let read: Vec<&Technology> = techs
        .iter()
        .filter(|t| t.source != TechSource::Descriptor)
        .collect();
    if read.is_empty() {
        return None;
    }
    let loose: Vec<String> = read
        .iter()
        .filter(|t| t.version.eq_ignore_ascii_case("latest") && t.source != TechSource::MiseLock)
        .map(|t| label(t))
        .collect();
    Some(if loose.is_empty() {
        Check {
            name: RUNTIME_PINNED.to_owned(),
            value: CheckValue::Ok,
            reason: "Pinned".into(),
            message: String::new(),
        }
    } else {
        Check {
            name: RUNTIME_PINNED.to_owned(),
            value: CheckValue::Watch,
            reason: "Unpinned".into(),
            message: message(&loose),
        }
    })
}

/// The cycle of `version`: the longest release name it equals or starts
/// with, followed by a `.` (`1.99.1` → `1.99`, `26.12.0` → `26`).
pub fn cycle_of<'a>(version: &str, releases: &'a [EolRelease]) -> Option<&'a EolRelease> {
    releases
        .iter()
        .filter(|r| {
            version == r.name
                || version
                    .strip_prefix(r.name.as_str())
                    .is_some_and(|rest| rest.starts_with(['.', '-']))
        })
        .max_by_key(|r| r.name.len())
}

/// `runtime-eol` (RFC 0008 §4.2, decision O5): to do once a version is past
/// its end of life by more than `grace_days`, to watch before; unknown
/// without an answer from the source (`eol` gives `None` past
/// `eol_max_age`), never good. Writes each technology's `support`. Only a
/// technology with a product and a version that starts with a digit is
/// judged; none, no check.
pub fn runtime_eol<'a>(
    techs: &mut [Technology],
    eol: impl Fn(&str) -> Option<&'a [EolRelease]>,
    today: Date,
    grace_days: i32,
) -> Option<Check> {
    let mut judged: Vec<(CheckValue, &'static str, String)> = Vec::new();
    for t in techs.iter_mut() {
        let Some(product) = t.product.as_deref() else {
            continue;
        };
        if !t.version.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let (value, reason) = match eol(product) {
            None => {
                t.support = Some(Support::Unknown);
                (CheckValue::Unknown, "NoAnswer")
            }
            Some(releases) => match cycle_of(&t.version, releases) {
                None => {
                    t.support = Some(Support::Unknown);
                    (CheckValue::Unknown, "UnknownVersion")
                }
                Some(r) if r.is_eol => {
                    t.support = Some(Support::Eol);
                    t.eol_from = r.eol_from.map(|d| d.to_string());
                    // No date: the grace cannot be counted, watch (closed
                    // hypothesis: never good, never more than said).
                    let past = r
                        .eol_from
                        .and_then(|d| d.until(today).ok())
                        .is_some_and(|s| s.get_days() > grace_days);
                    if past {
                        (CheckValue::Todo, "EolPastGrace")
                    } else {
                        (CheckValue::Watch, "EolWithinGrace")
                    }
                }
                Some(r) => {
                    t.support = Some(Support::Maintained);
                    t.eol_from = r.eol_from.map(|d| d.to_string());
                    (CheckValue::Ok, "Maintained")
                }
            },
        };
        let what = match (value, &t.eol_from) {
            (CheckValue::Todo | CheckValue::Watch, Some(d)) => {
                format!("{} end of life since {d}", label(t))
            }
            _ => label(t),
        };
        judged.push((value, reason, what));
    }
    let worst = judged.iter().map(|(v, _, _)| *v).min()?;
    let at_worst: Vec<&(CheckValue, &str, String)> =
        judged.iter().filter(|(v, _, _)| *v == worst).collect();
    // "No answer" outweighs "unknown version": the source is what to fix.
    let reason = at_worst
        .iter()
        .map(|(_, r, _)| *r)
        .find(|r| *r == "NoAnswer")
        .or_else(|| at_worst.first().map(|(_, r, _)| *r))
        .unwrap_or("NoAnswer");
    let items: Vec<String> = at_worst.iter().map(|(_, _, m)| m.clone()).collect();
    Some(Check {
        name: RUNTIME_EOL.to_owned(),
        value: worst,
        reason: reason.to_owned(),
        message: if worst == CheckValue::Ok {
            String::new()
        } else {
            message(&items)
        },
    })
}

#[cfg(test)]
mod tests;
