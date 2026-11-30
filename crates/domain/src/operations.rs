//! The Exploitation tab's links, runbook and team contact (RFC 0018): pure
//! functions, no I/O. A link is built from a template validated at start
//! and values the operator already knows; it is never called.

use std::collections::BTreeMap;

use catalog_api::{Check, CheckValue, Descriptor, safe_link};

use crate::build::{CheckProvider, Tab};

/// Longest built link (RFC 0008 §7.3).
pub const MAX_URL: usize = 2048;
/// Longest template (`features.operations.links[].url`).
pub const MAX_TEMPLATE: usize = 1024;
/// Most links of one object (RFC 0018 §4.2, threat T3).
pub const MAX_LINKS: usize = catalog_api::MAX_OPERATIONS_LINKS;
/// Longest link title.
pub const MAX_TITLE: usize = 40;
/// Longest team contact (RFC 0018 §4.2).
pub const MAX_CONTACT: usize = 256;
/// The namespace annotation of a team's contact (decision 1).
pub const ANNOTATION_CONTACT: &str = "platform.weebo.io/contact";
/// The only variables a template may name (RFC 0018 §4.2).
pub const VARIABLES: [&str; 6] = [
    "component",
    "namespace",
    "team",
    "system",
    "argocdApp",
    "repo",
];

/// What fills a template; `None`: absent for this object, the link is dropped.
#[derive(Clone, Copy, Debug, Default)]
pub struct Vars<'a> {
    pub component: Option<&'a str>,
    pub namespace: Option<&'a str>,
    pub team: Option<&'a str>,
    pub system: Option<&'a str>,
    pub argocd_app: Option<&'a str>,
    pub repo: Option<&'a str>,
}

impl<'a> Vars<'a> {
    fn get(&self, name: &str) -> Option<&'a str> {
        match name {
            "component" => self.component,
            "namespace" => self.namespace,
            "team" => self.team,
            "system" => self.system,
            "argocdApp" => self.argocd_app,
            "repo" => self.repo,
            _ => None,
        }
    }
}

/// Percent-encoding: only `A-Z a-z 0-9 - . _ ~` stay.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The `{name}`s of a template, in order; `None` on a `{` never closed.
pub fn variables(template: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let after = rest.get(start.saturating_add(1)..).unwrap_or_default();
        let end = after.find('}')?;
        out.push(after.get(..end).unwrap_or_default());
        rest = after.get(end.saturating_add(1)..).unwrap_or_default();
    }
    Some(out)
}

/// `template` with each variable replaced by its encoded value (RFC 0018
/// §5.1). `None` when a variable is absent, unknown, or worth `.` / `..`
/// (a browser resolves `/d/../x`, even encoded), or when the result is not
/// an `https://` link of 2 048 bytes at most: never a link half filled.
pub fn link(template: &str, vars: &Vars<'_>) -> Option<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(rest.get(..start)?);
        let after = rest.get(start.saturating_add(1)..)?;
        let end = after.find('}')?;
        let value = vars.get(after.get(..end)?)?;
        if value.is_empty() || value == "." || value == ".." {
            return None;
        }
        out.push_str(&encode(value));
        rest = after.get(end.saturating_add(1)..)?;
    }
    out.push_str(rest);
    (out.len() <= MAX_URL && !out.chars().any(char::is_control))
        .then(|| safe_link(&out).map(str::to_owned))
        .flatten()
}

/// `https://<host>…` whose host is fixed: not empty, no `@` (credentials),
/// no `{` (a value never chooses the host, threat T1). Shared with RFC 0019.
pub fn fixed_host(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|r| r.split(['/', '?', '#']).next())
        .is_some_and(|h| !h.is_empty() && !h.contains(['@', '{', '}']))
}

/// Unicode `Cf` (format) characters: bidi controls, zero widths, tags.
/// Hand-kept (the category is small and stable) rather than a dependency.
pub fn is_format(c: char) -> bool {
    matches!(u32::from(c),
        0x00AD
        | 0x0600..=0x0605
        | 0x061C
        | 0x06DD
        | 0x070F
        | 0x0890..=0x0891
        | 0x08E2
        | 0x180E
        | 0x200B..=0x200F
        | 0x202A..=0x202E
        | 0x2060..=0x2064
        | 0x2066..=0x206F
        | 0xFEFF
        | 0xFFF9..=0xFFFB
        | 0x110BD
        | 0x110CD
        | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A
        | 0xE0001
        | 0xE0020..=0xE007F)
}

/// Text shown as text: control and format characters dropped, trimmed,
/// `max` characters at most.
pub fn clean_text(s: &str, max: usize) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control() && !is_format(*c))
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A team's contact, from its namespace's annotations (RFC 0018 §4.2):
/// text, bounded, never a control or format character. `None`: absent or
/// empty. Whether it is a link is the portal's call (`safe_link`).
pub fn contact_of(annotations: &BTreeMap<String, String>) -> Option<String> {
    let text = clean_text(annotations.get(ANNOTATION_CONTACT)?, MAX_CONTACT);
    (!text.is_empty()).then_some(text)
}

/// The runbook of a descriptor: its first `metadata.links` entry titled
/// `runbook`, case and surrounding spaces aside (RFC 0018 §4.2).
pub fn runbook(descriptor: &Descriptor) -> Option<&str> {
    descriptor
        .links
        .iter()
        .find(|l| {
            l.title
                .as_deref()
                .is_some_and(|t| t.trim().eq_ignore_ascii_case("runbook"))
        })
        .map(|l| l.url.as_str())
}

pub const RUNBOOK: &str = "runbook";

/// `runbook` (RFC 0018 §4.2, Déploiement tab so it lands in the
/// `Component`): on a `production` project with at least one Argo CD
/// facet, `watch` without a runbook, `ok` with one; any other project has
/// no such check. Reads the descriptor only (threat T5).
pub struct Runbook;

/// What the `runbook` check reads: the descriptor and the facets, never
/// the `CatalogOperations` (threat T5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunbookFacts {
    /// `spec.lifecycle` is `production`.
    pub production: bool,
    /// At least one Argo CD facet.
    pub deployed: bool,
    /// A link titled `runbook` in `metadata.links`.
    pub declared: bool,
}

impl RunbookFacts {
    pub fn of(descriptor: &Descriptor, deployed: bool) -> Self {
        Self {
            production: descriptor
                .lifecycle
                .as_deref()
                .is_some_and(|l| l.trim().eq_ignore_ascii_case("production")),
            deployed,
            declared: runbook(descriptor).is_some(),
        }
    }
}

impl CheckProvider for Runbook {
    type Facts = RunbookFacts;

    fn tab(&self) -> Tab {
        Tab::Deployment
    }

    fn checks(&self, facts: &RunbookFacts) -> Vec<Check> {
        if !facts.production || !facts.deployed {
            return Vec::new();
        }
        let (value, reason, message) = if facts.declared {
            (
                CheckValue::Ok,
                "RunbookDeclared",
                "a runbook is declared in metadata.links",
            )
        } else {
            (
                CheckValue::Watch,
                "RunbookMissing",
                "no link titled runbook in metadata.links of catalog-info.yaml",
            )
        };
        vec![Check {
            name: RUNBOOK.to_owned(),
            value,
            reason: reason.to_owned(),
            message: message.to_owned(),
        }]
    }
}

#[cfg(test)]
mod tests;
