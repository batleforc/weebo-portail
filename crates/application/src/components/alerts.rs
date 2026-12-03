//! The firing alerts in the projects pass (RFC 0019 §4.2, decision 9): read
//! before the pass, attached here to the `CatalogOperations` the pass
//! already builds, and written with its links by `sweep_operations`, the
//! only writer. Nothing of a pass's time enters a status (decision 10):
//! `since` is the source's start, or first seen and carried over.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{Alert, AlertSeverity, CatalogOperationsStatus, Condition, TargetKind};
use catalog_domain::ApplicationView;
use catalog_domain::alerts::{AttachRule, UNREACHABLE, bound, stored, target};
use jiff::{SignedDuration, Timestamp};

use super::{BuildView, OperationsWant};
use crate::alerts::SourceRead;

/// Stale alerts of a silent source are dropped past this; its condition stays.
pub const STALE_FOR: SignedDuration = SignedDuration::from_hours(24);

/// `[features.alerts]`: each source's id and how its alerts are attached,
/// in the configuration's order.
#[derive(Clone, Debug, Default)]
pub struct AlertsSettings {
    pub sources: Vec<(String, AttachRule)>,
}

/// What a source gave this pass, for its metrics and its beat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlertSourceReport {
    pub id: String,
    pub up: bool,
    pub firing: BTreeMap<AlertSeverity, u64>,
    pub unmatched: u64,
}

/// The cause's code: a secret that could not be read at start, or anything else.
fn reason_of(cause: &str) -> &'static str {
    if cause == "SecretUnreadable" {
        "SecretUnreadable"
    } else {
        "Unreachable"
    }
}

/// Attaches each source's alerts to the wanted `CatalogOperations` of its
/// component, in their own namespace (never a public copy, decision 11).
/// A silent source keeps its previous alerts, `stale`, for 24 h, under its
/// condition. Returns one report per source.
#[expect(
    clippy::too_many_arguments,
    reason = "what the pass already holds, passed as is"
)]
pub(super) fn attach(
    wanted: &mut [OperationsWant],
    existing: &[BuildView<CatalogOperationsStatus>],
    settings: &AlertsSettings,
    reads: &[SourceRead],
    team_namespaces: &BTreeSet<String>,
    apps: Option<&[ApplicationView]>,
    public_namespace: &str,
    now: Timestamp,
) -> Vec<AlertSourceReport> {
    let previous: BTreeMap<(&str, &str), &CatalogOperationsStatus> = existing
        .iter()
        .filter_map(|e| Some(((e.namespace.as_str(), e.name.as_str()), e.status.as_ref()?)))
        .collect();
    let own = |w: &OperationsWant| w.namespace != public_namespace;
    let mut projects: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut bricks: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (i, w) in wanted.iter().enumerate().filter(|(_, w)| own(w)) {
        match w.target.kind {
            TargetKind::Component if w.namespace == w.target.namespace => {
                projects.insert((w.target.namespace.clone(), w.target.name.clone()), i);
            }
            TargetKind::Resource => {
                // A brick knows its Application by name only (RFC 0018 §4.2):
                // two of one name (another Argo CD namespace) is ambiguous,
                // and the brick takes no alert rather than another's.
                let mut same = apps
                    .into_iter()
                    .flatten()
                    .filter(|a| a.name == w.target.name);
                let dest = match (same.next(), same.next()) {
                    (Some(a), None) => a.destination_namespace.clone(),
                    _ => None,
                };
                if let Some(dest) = dest {
                    bricks.insert((dest, w.target.name.clone()), i);
                }
            }
            TargetKind::Component => {}
        }
    }
    let mut alerts: Vec<Vec<Alert>> = vec![Vec::new(); wanted.len()];
    let mut conditions: Vec<Vec<Condition>> = vec![Vec::new(); wanted.len()];
    let mut unmatched_in: BTreeMap<String, u32> = BTreeMap::new();
    let mut reports = Vec::new();
    for (id, rule) in &settings.sources {
        let mut report = AlertSourceReport {
            id: id.clone(),
            ..AlertSourceReport::default()
        };
        let outcome = reads
            .iter()
            .find(|r| r.id == *id)
            .map_or_else(|| Err("not read".to_owned()), |r| r.outcome.clone());
        match outcome {
            Ok(list) => {
                report.up = true;
                for a in &list {
                    let found = target(a, rule).and_then(|(ns, name)| {
                        let at = if team_namespaces.contains(&ns) {
                            projects.get(&(ns.clone(), name.clone()))
                        } else {
                            None
                        }
                        .or_else(|| bricks.get(&(ns.clone(), name)))
                        .copied();
                        if at.is_none() && team_namespaces.contains(&ns) {
                            let n = unmatched_in.entry(ns).or_default();
                            *n = n.saturating_add(1);
                        }
                        at
                    });
                    let (Some(i), Some(w)) = (found, found.and_then(|i| wanted.get(i))) else {
                        report.unmatched = report.unmatched.saturating_add(1);
                        continue;
                    };
                    // Gatus and Uptime Kuma: first seen, carried while it fires.
                    let since = match &a.since {
                        Some(s) if rule.kind.has_start() => s.clone(),
                        _ => previous
                            .get(&(w.namespace.as_str(), w.name.as_str()))
                            .and_then(|p| {
                                p.alerts
                                    .iter()
                                    .find(|o| o.source == *id && o.name == a.name)
                            })
                            .map_or_else(|| now.to_string(), |o| o.since.clone()),
                    };
                    let n = report.firing.entry(a.severity).or_default();
                    *n = n.saturating_add(1);
                    if let Some(slot) = alerts.get_mut(i) {
                        slot.push(stored(id, a, since, rule));
                    }
                }
                if !list.is_empty() && report.unmatched == u64::try_from(list.len()).unwrap_or(0) {
                    tracing::warn!(
                        source = %id,
                        namespace_label = %rule.namespace_label,
                        component_label = %rule.component_label,
                        "no alert of this source is attached to a component: check its labels"
                    );
                }
            }
            Err(cause) => {
                tracing::warn!(source = %id, %cause, "alert source silent");
                let message = format!("{id}: {cause}");
                for (i, w) in wanted.iter().enumerate().filter(|(_, w)| own(w)) {
                    let before = previous.get(&(w.namespace.as_str(), w.name.as_str()));
                    let since = before
                        .and_then(|p| {
                            p.alert_conditions.iter().find(|c| {
                                c.type_ == UNREACHABLE && c.message.starts_with(&format!("{id}:"))
                            })
                        })
                        .and_then(|c| c.last_transition_time.clone());
                    let expired = since
                        .as_deref()
                        .and_then(|t| t.parse::<Timestamp>().ok())
                        .is_some_and(|t| now.duration_since(t) > STALE_FOR);
                    if !expired && let Some(slot) = alerts.get_mut(i) {
                        slot.extend(
                            before
                                .into_iter()
                                .flat_map(|p| p.alerts.iter())
                                .filter(|o| o.source == *id)
                                .map(|o| Alert {
                                    stale: true,
                                    ..o.clone()
                                }),
                        );
                    }
                    if let Some(slot) = conditions.get_mut(i) {
                        slot.push(Condition {
                            type_: UNREACHABLE.into(),
                            status: "True".into(),
                            reason: reason_of(&cause).into(),
                            message: message.clone(),
                            last_transition_time: Some(since.unwrap_or_else(|| now.to_string())),
                        });
                    }
                }
            }
        }
        reports.push(report);
    }
    for (i, w) in wanted.iter_mut().enumerate().filter(|(_, w)| own(w)) {
        let (kept, truncated) = bound(alerts.get_mut(i).map(std::mem::take).unwrap_or_default());
        w.status.alerts = kept;
        w.status.alerts_truncated = truncated;
        w.status.alerts_unmatched = unmatched_in.get(&w.namespace).copied().unwrap_or(0);
        w.status.alert_conditions = conditions
            .get_mut(i)
            .map(std::mem::take)
            .unwrap_or_default();
    }
    reports
}
