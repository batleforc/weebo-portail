//! The Interfaces tab (RFC 0008 phase 4): the `kind: API` documents of a
//! descriptor, where their definition is (`$text` relative, in line, or a
//! URL kept as a link and never downloaded), whether it is readable, the
//! hosts of the `IngressRoute`s tied to the project, and the `api-spec` and
//! `api-exposure` checks drawn from them.
//!
//! Untrusted input everywhere (threats T4, T5, T6, T12): a `$text` is a path
//! chosen by a contributor ([`RepoPath::parse`] refuses anything that could
//! leave the repository), a definition is a file of 1 MiB at most of which
//! only « readable or not » is kept, a `match` rule of Traefik is read by a
//! strict pattern, and a route ties to a project only by its label, from a
//! namespace allowed to say so. Pure functions: the answers come in.

use std::collections::BTreeSet;

use catalog_api::{
    Check, CheckValue, ComponentStatus, Interface, LABEL_COMPONENT, MAX_HOSTS, MAX_INTERFACES,
    SpecState, safe_link,
};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;

use crate::build::{CheckProvider, Tab};

pub const API_SPEC: &str = "api-spec";
pub const API_EXPOSURE: &str = "api-exposure";
/// Longest `$text` path (RFC 0008 §5.3).
pub const MAX_PATH: usize = 200;
/// Largest definition read (RFC 0008 §4.2, threat T6).
pub const MAX_DEFINITION: usize = 1024 * 1024;
const MAX_URL: usize = 2048;
/// Routes and `match` rules looked at in one `IngressRoute`.
const MAX_ROUTES: usize = 32;
const MAX_MATCH: usize = 1024;
/// Longest `catalog.weebo.io/component` value kept: `<namespace>.<name>`.
const MAX_LABEL: usize = 63 + 1 + 253;
/// Interfaces named in a check's message; the rest are counted.
const NAMED: usize = 8;

/// Why a `$text` path is refused: it is then never asked of a forge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("empty path")]
    Empty,
    #[error("longer than {MAX_PATH} bytes")]
    TooLong,
    #[error("absolute path")]
    Absolute,
    #[error("a scheme or a drive")]
    Scheme,
    #[error("percent-encoded")]
    Encoded,
    #[error("leaves the repository (..)")]
    Parent,
    #[error("a character or a segment outside [A-Za-z0-9._-]")]
    Character,
}

/// A path in the repository of the project, from a `$text` (RFC 0008 §5.3).
/// Only ASCII letters, digits, `.`, `_`, `-` and `/` between non-empty
/// segments; never `..`, `.`, absolute, a scheme, a drive, nor `%`: what is
/// asked of the forge is exactly what was written, below the repository's
/// root. A leading `./` is dropped.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RepoPath(String);

impl RepoPath {
    pub fn parse(s: &str) -> Result<Self, PathError> {
        if s.is_empty() {
            return Err(PathError::Empty);
        }
        if s.len() > MAX_PATH {
            return Err(PathError::TooLong);
        }
        if s.starts_with(['/', '\\']) {
            return Err(PathError::Absolute);
        }
        if s.contains(':') {
            return Err(PathError::Scheme);
        }
        if s.contains('%') {
            return Err(PathError::Encoded);
        }
        let rest = s.strip_prefix("./").unwrap_or(s);
        for segment in rest.split('/') {
            if segment == ".." {
                return Err(PathError::Parent);
            }
            let ok = !segment.is_empty()
                && segment != "."
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
            if !ok {
                return Err(PathError::Character);
            }
        }
        Ok(Self(rest.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a definition is (`spec.definition` of a `kind: API`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Definition {
    /// The definition itself, in line in the descriptor (64 KiB at most).
    Inline(String),
    /// `$text: ./path`: read on the forge at the head commit.
    Relative(RepoPath),
    /// `$text` towards a URL: never downloaded (threat T4); an `https://`
    /// one is kept as a link.
    Url(Option<String>),
    /// `$text` that is neither a URL nor a path inside the repository.
    Refused(PathError),
}

/// One `kind: API` of the descriptor, read strictly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiDecl {
    pub name: String,
    pub type_: String,
    pub lifecycle: String,
    pub owner: String,
    pub definition: Definition,
}

/// `<scheme>:` at the start (RFC 3986), `javascript:` and `C:` included.
fn has_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// A `$text` value: a URL, else a path of the repository.
pub fn classify(text: &str) -> Definition {
    let text = text.trim();
    if has_scheme(text) || text.starts_with("//") {
        let link = (text.len() <= MAX_URL && !text.chars().any(char::is_control))
            .then(|| safe_link(text))
            .flatten()
            .map(str::to_owned);
        return Definition::Url(link);
    }
    match RepoPath::parse(text) {
        Ok(p) => Definition::Relative(p),
        Err(e) => Definition::Refused(e),
    }
}

fn word(v: Option<&Value>, max: usize) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control))
        .map(str::to_owned)
}

/// One `kind: API` document (RFC 0008 §4.2, [R5]): `metadata.name`,
/// `spec.type`, `spec.lifecycle`, `spec.owner` required; `spec.definition`
/// a string, or `{$text: …}` and nothing else. The error names the field.
pub fn api(doc: &Value) -> Result<ApiDecl, &'static str> {
    let name = word(doc.pointer("/metadata/name"), 63)
        .filter(|n| {
            n.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .ok_or("metadata.name")?;
    let type_ = word(doc.pointer("/spec/type"), 63).ok_or("spec.type")?;
    let lifecycle = word(doc.pointer("/spec/lifecycle"), 63).ok_or("spec.lifecycle")?;
    let owner = word(doc.pointer("/spec/owner"), 253).ok_or("spec.owner")?;
    let definition = match doc.pointer("/spec/definition") {
        Some(Value::String(s)) => Definition::Inline(s.clone()),
        Some(Value::Object(o)) if o.len() == 1 => match o.get("$text") {
            Some(Value::String(t)) => classify(t),
            _ => return Err("spec.definition"),
        },
        _ => return Err("spec.definition"),
    };
    Ok(ApiDecl {
        name,
        type_,
        lifecycle,
        owner,
        definition,
    })
}

#[derive(Deserialize)]
struct Header {
    #[serde(default)]
    openapi: Option<IgnoredAny>,
    #[serde(default)]
    asyncapi: Option<IgnoredAny>,
    #[serde(default)]
    info: Option<Info>,
    #[serde(default)]
    paths: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Info {
    #[serde(default)]
    title: Option<String>,
}

/// The top keys of a YAML or JSON document, nothing kept but them. No
/// anchor nor alias (no billion laughs), depth bounded.
fn header(text: &str) -> Option<Header> {
    let options = serde_saphyr::options! {
        budget: serde_saphyr::budget! {
            max_aliases: 0,
            max_anchors: 0,
            max_documents: 1,
            max_depth: 128,
        },
    };
    serde_saphyr::from_str_with_options(text, options).ok()
}

/// The types [`spec_state`] has a rule for: any other is never read.
pub fn judged(type_: &str) -> bool {
    matches!(type_, "openapi" | "asyncapi" | "graphql" | "grpc")
}

/// Whether a definition of `type_` is readable (RFC 0008 §4.2). For
/// `openapi`: YAML or JSON of 1 MiB at most with `openapi`, `info.title`
/// and `paths`. Hypotheses (the RFC defines `openapi` only): `asyncapi`
/// needs `asyncapi` and `info.title`; `graphql` and `grpc` a non-blank
/// text; any other type has no rule (`Unknown`). Nothing of it is kept.
pub fn spec_state(type_: &str, bytes: &[u8]) -> SpecState {
    if !judged(type_) {
        return SpecState::Unknown;
    }
    if bytes.len() > MAX_DEFINITION {
        return SpecState::Unreadable;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return SpecState::Unreadable;
    };
    let titled = |h: &Header| {
        h.info
            .as_ref()
            .and_then(|i| i.title.as_deref())
            .is_some_and(|t| !t.trim().is_empty())
    };
    let ok = match type_ {
        "openapi" => {
            header(text).is_some_and(|h| h.openapi.is_some() && h.paths.is_some() && titled(&h))
        }
        "asyncapi" => header(text).is_some_and(|h| h.asyncapi.is_some() && titled(&h)),
        "graphql" | "grpc" => !text.trim().is_empty(),
        _ => return SpecState::Unknown,
    };
    if ok {
        SpecState::Readable
    } else {
        SpecState::Unreadable
    }
}

/// The entry of `decl` in the status, its definition judged as `spec`.
/// The path or the link only: never a byte of the definition (threat T5).
pub fn interface(decl: &ApiDecl, spec: SpecState) -> Interface {
    Interface {
        name: decl.name.clone(),
        type_: decl.type_.clone(),
        lifecycle: decl.lifecycle.clone(),
        owner: decl.owner.clone(),
        path: match &decl.definition {
            Definition::Relative(p) => Some(p.as_str().to_owned()),
            _ => None,
        },
        link: match &decl.definition {
            Definition::Url(l) => l.clone(),
            _ => None,
        },
        spec,
    }
}

/// `api-spec` and `api-exposure` (RFC 0008 §4.2): written in the
/// `Component` (onglet Interfaces), from its `interfaces` and
/// `exposedHosts`.
pub struct InterfaceChecks;

fn names(all: &[&Interface]) -> String {
    let mut m = all
        .iter()
        .take(NAMED)
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if let Some(more) = all.len().checked_sub(NAMED).filter(|n| *n > 0) {
        m.push_str(&format!(" (and {more} more)"));
    }
    m
}

fn check(name: &str, value: CheckValue, reason: &str, message: String) -> Check {
    Check {
        name: name.to_owned(),
        value,
        reason: reason.to_owned(),
        message: message.chars().take(1024).collect(),
    }
}

impl CheckProvider for InterfaceChecks {
    type Facts = ComponentStatus;

    fn tab(&self) -> Tab {
        Tab::Interfaces
    }

    /// `api-spec`: « à faire » when a declared interface has no readable
    /// definition; « inconnu » when one was not read (a URL, a path out of
    /// the repository). `api-exposure`: « à surveiller » when the project
    /// declares an interface and exposes no host, or the reverse; judged
    /// for the project, not per host (correction V8). Nothing declared nor
    /// exposed: no line.
    fn checks(&self, status: &ComponentStatus) -> Vec<Check> {
        let mut out = Vec::new();
        let of = |s: SpecState| -> Vec<&Interface> {
            status.interfaces.iter().filter(|i| i.spec == s).collect()
        };
        if !status.interfaces.is_empty() {
            let unreadable = of(SpecState::Unreadable);
            let unknown = of(SpecState::Unknown);
            out.push(if !unreadable.is_empty() {
                check(
                    API_SPEC,
                    CheckValue::Todo,
                    "SpecUnreadable",
                    format!("no readable definition: {}", names(&unreadable)),
                )
            } else if !unknown.is_empty() {
                check(
                    API_SPEC,
                    CheckValue::Unknown,
                    "SpecNotRead",
                    format!("definition not read: {}", names(&unknown)),
                )
            } else {
                check(
                    API_SPEC,
                    CheckValue::Ok,
                    "SpecReadable",
                    "every declared definition is readable".to_owned(),
                )
            });
        }
        let declared = !status.interfaces.is_empty();
        let exposed = !status.exposed_hosts.is_empty();
        match (declared, exposed) {
            (true, false) => out.push(check(
                API_EXPOSURE,
                CheckValue::Watch,
                "NotExposed",
                "declares an interface and exposes no host".to_owned(),
            )),
            (false, true) => out.push(check(
                API_EXPOSURE,
                CheckValue::Watch,
                "NotDeclared",
                format!(
                    "exposes {} without declaring an interface",
                    status.exposed_hosts.join(", ")
                ),
            )),
            (true, true) => out.push(check(
                API_EXPOSURE,
                CheckValue::Ok,
                "Exposed",
                format!("exposes {}", status.exposed_hosts.join(", ")),
            )),
            (false, false) => {}
        }
        out
    }
}

/// What the domain keeps of one `IngressRoute` (`traefik.io/v1alpha1`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteView {
    pub namespace: String,
    pub name: String,
    /// `catalog.weebo.io/component`, when it is there and bounded.
    pub component: Option<String>,
    pub hosts: Vec<String>,
}

/// A lower-case host name: labels of 1 to 63, 253 at most, no wildcard.
fn host(s: &str) -> bool {
    s.len() <= 253
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

/// The hosts of a Traefik `match` rule (RFC 0008 §6.5), by a strict
/// pattern on ``Host(`…`)`` (and v2's ``Host(`a`, `b`)``). `None` when the
/// rule is not understood: a malformed or negated `Host`, a host that is
/// not one. Other matchers (`PathPrefix`, `HostRegexp`…) add nothing.
pub fn match_hosts(rule: &str) -> Option<Vec<String>> {
    if rule.len() > MAX_MATCH {
        return None;
    }
    let mut out = Vec::new();
    let mut rest = rule;
    while let Some((before, after)) = rest.split_once("Host(") {
        let prev = before.trim_end().chars().last();
        if before
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            || prev == Some('!')
        {
            return None;
        }
        let mut cur = after.trim_start();
        loop {
            let inner = cur.strip_prefix('`')?;
            let (name, tail) = inner.split_once('`')?;
            if !host(name) {
                return None;
            }
            out.push(name.to_ascii_lowercase());
            cur = tail.trim_start();
            if let Some(next) = cur.strip_prefix(',') {
                cur = next.trim_start();
                continue;
            }
            cur = cur.strip_prefix(')')?;
            break;
        }
        rest = cur;
    }
    Some(out)
}

/// One `IngressRoute` as the apiserver lists it. `None` when its name or
/// namespace is not a DNS name. A rule not understood is ignored, the
/// others are kept; 32 routes and 32 hosts at most.
pub fn route(v: &Value) -> Option<RouteView> {
    let meta = v.get("metadata")?;
    let name = meta.get("name")?.as_str()?;
    let namespace = meta.get("namespace")?.as_str()?;
    if !(crate::objects::dns(namespace, 63) && crate::objects::dns(name, 253)) {
        return None;
    }
    let component = meta
        .get("labels")
        .and_then(|l| l.get(LABEL_COMPONENT))
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty() && c.len() <= MAX_LABEL)
        .map(str::to_owned);
    let hosts: BTreeSet<String> = v
        .pointer("/spec/routes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_ROUTES)
        .filter_map(|r| r.get("match").and_then(Value::as_str))
        .filter_map(match_hosts)
        .flatten()
        .collect();
    Some(RouteView {
        namespace: namespace.to_owned(),
        name: name.to_owned(),
        component,
        hosts: hosts.into_iter().take(MAX_HOSTS).collect(),
    })
}

/// The hosts the project `namespace/name` exposes, sorted, 32 at most. A
/// route belongs to it **only** by the label `catalog.weebo.io/component:
/// <namespace>.<name>`, and only when its own namespace may say so
/// (`label_allowed`: the team's own, or one without team; threat T12).
pub fn exposed_hosts(
    namespace: &str,
    name: &str,
    routes: &[RouteView],
    label_allowed: impl Fn(&str) -> bool,
) -> Vec<String> {
    let label = format!("{namespace}.{name}");
    let set: BTreeSet<&String> = routes
        .iter()
        .filter(|r| r.component.as_deref() == Some(label.as_str()) && label_allowed(&r.namespace))
        .flat_map(|r| r.hosts.iter())
        .collect();
    set.into_iter().take(MAX_HOSTS).cloned().collect()
}

/// The interfaces kept from a descriptor: 16 at most (RFC 0008 §6.1).
pub fn bounded(mut all: Vec<Interface>) -> Vec<Interface> {
    all.truncate(MAX_INTERFACES);
    all
}

/// The link of the Exploitation tab (RFC 0008 phase 5, §7.3): `template`
/// with `{component}` replaced by `component`, percent-encoded. `None`
/// unless the result is an `https://` link of 2048 bytes at most: nothing
/// is ever called, the link is only built.
pub fn dashboard_url(template: &str, component: &str) -> Option<String> {
    let encoded: String = component
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let url = template.replace("{component}", &encoded);
    (url.len() <= MAX_URL && !url.chars().any(char::is_control))
        .then(|| safe_link(&url).map(str::to_owned))
        .flatten()
}

#[cfg(test)]
mod tests;
