//! The firing alerts of a component (RFC 0019): pure functions, no I/O.
//! Each source's adapter gives a list of [`FiringAlert`]; here they are
//! attached to a component (§4.1, decision 12), cleaned, bounded and
//! sorted. On the model of `technologies::eol`.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{Alert, AlertSeverity, safe_link};

use crate::operations::clean_text;

pub mod prometheus;

/// Most alerts kept per component (RFC 0019 §4.2, threat T7).
pub const MAX_ALERTS: usize = 16;
/// Most labels read per alert.
pub const MAX_LABELS: usize = 64;
pub const MAX_NAME: usize = 128;
pub const MAX_SUMMARY: usize = 256;
/// Most sources configured.
pub const MAX_SOURCES: usize = 8;
/// Largest answer read from a source (RFC 0019 §6.2).
pub const MAX_ANSWER: usize = 4 * 1024 * 1024;
/// The beat of a source in the index: `alerts:<id>`.
pub const BEAT_PREFIX: &str = catalog_api::BEAT_ALERTS_PREFIX;
/// The condition of a source that did not answer.
pub const UNREACHABLE: &str = "AlertSourceUnreachable";

/// One alert as a source says it, before it is attached. `labels`: those
/// the attachment reads, 64 at most.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FiringAlert {
    pub name: String,
    pub severity: AlertSeverity,
    /// The source's start (`startsAt`); `None`: first seen (Gatus, Uptime Kuma).
    pub since: Option<String>,
    pub summary: Option<String>,
    pub link: Option<String>,
    pub labels: BTreeMap<String, String>,
}

/// `kind` of a source (RFC 0019 §4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Alertmanager,
    Grafana,
    Gatus,
    UptimeKuma,
    /// RFC 0020 §6.3: a kind a plugin brings; attached by labels, like
    /// Alertmanager's.
    Plugin,
}

impl SourceKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "alertmanager" => Some(Self::Alertmanager),
            "grafana" => Some(Self::Grafana),
            "gatus" => Some(Self::Gatus),
            "uptime-kuma" => Some(Self::UptimeKuma),
            _ => None,
        }
    }

    /// Gatus and Uptime Kuma give no stable start: `since` is first seen.
    pub const fn has_start(self) -> bool {
        matches!(self, Self::Alertmanager | Self::Grafana | Self::Plugin)
    }
}

/// How a source's alerts are attached (RFC 0019 §4.1, decisions 12, 13).
#[derive(Clone, Debug)]
pub struct AttachRule {
    pub kind: SourceKind,
    pub namespace_label: String,
    pub component_label: String,
    /// `None`: any team namespace.
    pub namespaces: Option<BTreeSet<String>>,
    /// Hosts a link may lead to; empty: no link kept (T6).
    pub link_hosts: Vec<String>,
}

/// `(namespace, component)` an alert names, by the table of §4.1, if its
/// namespace is allowed by `namespaces` (T5). Not yet checked against what
/// exists: that is the pass's.
pub fn target(alert: &FiringAlert, rule: &AttachRule) -> Option<(String, String)> {
    let get = |k: &str| {
        alert
            .labels
            .get(k)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
    };
    let (ns, name) = match rule.kind {
        SourceKind::Alertmanager | SourceKind::Grafana | SourceKind::Plugin => {
            (get(&rule.namespace_label)?, get(&rule.component_label)?)
        }
        SourceKind::Gatus => (get("group")?, get("name")?),
        SourceKind::UptimeKuma => get("monitor_name")?.split_once('/')?,
    };
    let allowed = rule.namespaces.as_ref().is_none_or(|n| n.contains(ns));
    (allowed && !ns.is_empty() && !name.is_empty()).then(|| (ns.to_owned(), name.to_owned()))
}

/// `critical`, `warning`, `info`; anything else, or nothing, `unknown`.
pub fn severity_of(s: Option<&str>) -> AlertSeverity {
    match s.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("critical") => AlertSeverity::Critical,
        Some("warning") => AlertSeverity::Warning,
        Some("info") => AlertSeverity::Info,
        _ => AlertSeverity::Unknown,
    }
}

/// A link kept only when it is `https://` and its host is one of
/// `link_hosts` (T6): no credentials, no other host.
pub fn keep_link(link: Option<&str>, link_hosts: &[String]) -> Option<String> {
    let link = safe_link(link?.trim())?;
    let authority = link
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    if authority.contains('@') || link.len() > 2048 || link.chars().any(char::is_control) {
        return None;
    }
    let host = authority.rsplit_once(':').map_or(authority, |(h, _)| h);
    link_hosts
        .iter()
        .any(|h| h.eq_ignore_ascii_case(host))
        .then(|| link.to_owned())
}

/// The alert as stored: texts cleaned and bounded (T6), the link kept or
/// not, `since` given (the source's, or first seen).
pub fn stored(source: &str, a: &FiringAlert, since: String, rule: &AttachRule) -> Alert {
    Alert {
        source: source.to_owned(),
        name: clean_text(&a.name, MAX_NAME),
        severity: a.severity,
        since: clean_text(&since, 64),
        summary: a
            .summary
            .as_deref()
            .map(|s| clean_text(s, MAX_SUMMARY))
            .filter(|s| !s.is_empty()),
        link: keep_link(a.link.as_deref(), &rule.link_hosts),
        stale: false,
    }
}

fn rank(s: AlertSeverity) -> u8 {
    match s {
        AlertSeverity::Critical => 0,
        AlertSeverity::Warning => 1,
        AlertSeverity::Unknown => 2,
        AlertSeverity::Info => 3,
    }
}

/// Critical first, then the oldest; 16 kept, the rest counted.
pub fn bound(mut alerts: Vec<Alert>) -> (Vec<Alert>, u32) {
    alerts.sort_by(|a, b| {
        rank(a.severity)
            .cmp(&rank(b.severity))
            .then_with(|| a.since.cmp(&b.since))
            .then_with(|| a.source.cmp(&b.source))
            .then_with(|| a.name.cmp(&b.name))
    });
    let over = alerts.len().saturating_sub(MAX_ALERTS);
    alerts.truncate(MAX_ALERTS);
    (alerts, u32::try_from(over).unwrap_or(u32::MAX))
}

/// A source id: `^[a-z][a-z0-9-]{0,30}$` (it names a route, a beat, a metric).
pub fn source_id_ok(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && id.len() <= 31
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A source URL (RFC 0019 §4.3, decision 15, T9): `https://<host>[:port]…`
/// with a fixed host, or `http://<svc>.<ns>.svc[:port]…` inside the
/// cluster; never `@` nor `{`, 1 024 bytes at most.
pub fn source_url_ok(url: &str) -> bool {
    if url.len() > 1024 || url.contains('{') || url.chars().any(char::is_control) {
        return false;
    }
    if url.starts_with("https://") {
        return crate::operations::fixed_host(url);
    }
    let Some(authority) = url
        .strip_prefix("http://")
        .and_then(|r| r.split(['/', '?', '#']).next())
    else {
        return false;
    };
    if authority.contains('@') {
        return false;
    }
    let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    let parts: Vec<&str> = host.split('.').collect();
    let svc = matches!(parts.as_slice(), [svc, ns, "svc"] if label(svc) && label(ns));
    svc && (port.is_empty() || port.parse::<u16>().is_ok_and(|p| p > 0))
}

/// Labels kept from an answer: 64 at most, the rest ignored.
pub fn bounded_labels<'a>(
    labels: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> BTreeMap<String, String> {
    labels
        .into_iter()
        .take(MAX_LABELS)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

#[cfg(test)]
mod tests;
