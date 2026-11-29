//! The Interfaces tab in the projects pass (RFC 0008 phase 4): the
//! `kind: API` of the first location's descriptor, each definition judged
//! (in line, or read on the forge at the head commit by its `$text`
//! relative path: never a URL, never out of the repository, threat T4),
//! nothing of it kept but « readable or not » (threat T5), the hosts of the
//! `IngressRoute`s tied to the project (threat T12), and `api-spec` and
//! `api-exposure` through [`catalog_domain::build::StatusWriter`].

use std::collections::BTreeMap;

use catalog_api::{Check, ComponentStatus, Condition, LocationRef, SpecState, reason};
use catalog_domain::build::CheckProvider;
use catalog_domain::component::LocationRead;
use catalog_domain::interfaces::{
    ApiDecl, Definition, InterfaceChecks, RouteView, bounded, exposed_hosts, interface, judged,
    spec_state,
};
use catalog_domain::slug::Slug;
use jiff::Timestamp;

use super::{
    ComponentPass, ComponentReport, ComponentStore, ComponentView, FileRead, Forge, MirrorSource,
    Poll, failure,
};
use crate::technologies::EolSource;

/// `(slug, head, path, type)` of a definition read on a forge.
pub(super) type DefKey = (String, String, String, String);

/// The routes listed this pass, and which namespaces may tie to this project.
pub(super) type Routes<'a> = (&'a [RouteView], &'a dyn Fn(&str) -> bool);

impl<S: ComponentStore, F: Forge, M: MirrorSource, E: EolSource> ComponentPass<S, F, M, E> {
    /// The interfaces and exposed hosts of a confirmed project, and the
    /// Interfaces checks drawn from them. Off: none, and nothing left in
    /// the status. Without a fresh descriptor (forge unreachable), the
    /// last interfaces and their warning are kept; routes not listed keep
    /// the last hosts.
    #[expect(
        clippy::too_many_arguments,
        reason = "the pass's own state, split out of run_full: grouping it would be a struct for one call"
    )]
    pub(super) async fn interface_checks(
        &mut self,
        c: &ComponentView,
        status: &mut ComponentStatus,
        reads: &BTreeMap<LocationRef, LocationRead>,
        routes: Option<Routes<'_>>,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Vec<Check> {
        if !self.interfaces {
            status.interfaces.clear();
            status.exposed_hosts.clear();
            return Vec::new();
        }
        let old = c.status.clone().unwrap_or_default();
        status.exposed_hosts = match routes {
            Some((list, allowed)) => exposed_hosts(&c.namespace, &c.name, list, allowed),
            None => old.exposed_hosts.clone(),
        };
        let first = c.spec.locations.first();
        let fresh = match first.and_then(|l| reads.get(l).map(|r| (l, r))) {
            Some((
                l,
                LocationRead::Confirmed {
                    head: Some(head),
                    hints,
                    ..
                },
            )) => Some((
                l.clone(),
                head.clone(),
                hints.apis.clone(),
                hints.api_errors.clone(),
            )),
            _ => None,
        };
        match fresh {
            Some((loc, head, apis, errors)) => {
                let mut entries = Vec::new();
                for decl in &apis {
                    let spec = self
                        .definition(&loc, &head, decl, &old, now, poll, report)
                        .await;
                    entries.push(interface(decl, spec));
                }
                status.interfaces = bounded(entries);
                if !errors.is_empty() {
                    status.conditions.push(Condition {
                        type_: reason::INTERFACE_INVALID.to_owned(),
                        status: "True".to_owned(),
                        reason: reason::INTERFACE_INVALID.to_owned(),
                        message: format!("no entry for: {}", errors.join("; "))
                            .chars()
                            .take(1024)
                            .collect(),
                        last_transition_time: None,
                    });
                }
            }
            None => {
                status.interfaces = old.interfaces.clone();
                status.conditions.extend(
                    old.conditions
                        .iter()
                        .filter(|k| k.type_ == reason::INTERFACE_INVALID)
                        .cloned(),
                );
            }
        }
        InterfaceChecks.checks(status)
    }

    /// Whether one definition is readable. In line: judged here. A
    /// relative path: read at `head` on the first location's forge, once
    /// per commit; the forge silent, the last state of that interface is
    /// kept. A URL, or a path refused: never read, « inconnu ».
    #[expect(
        clippy::too_many_arguments,
        reason = "the pass's own state, split out of run_full"
    )]
    async fn definition(
        &mut self,
        loc: &LocationRef,
        head: &str,
        decl: &ApiDecl,
        old: &ComponentStatus,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> SpecState {
        let path = match &decl.definition {
            Definition::Inline(text) => return spec_state(&decl.type_, text.as_bytes()),
            Definition::Url(_) | Definition::Refused(_) => return SpecState::Unknown,
            // No rule for its type: nothing to judge, so nothing is fetched.
            Definition::Relative(_) if !judged(&decl.type_) => return SpecState::Unknown,
            Definition::Relative(p) => p,
        };
        let kept = || {
            old.interfaces
                .iter()
                .find(|i| i.name == decl.name && i.path.as_deref() == Some(path.as_str()))
                .map_or(SpecState::Unknown, |i| i.spec)
        };
        let (Some(i), Ok(slug)) = (
            self.forges.iter().position(|f| f.view.id == loc.forge),
            Slug::parse(&loc.slug),
        ) else {
            return SpecState::Unknown;
        };
        let key: DefKey = (
            slug.to_string(),
            head.to_owned(),
            path.as_str().to_owned(),
            decl.type_.clone(),
        );
        if let Some(set) = poll.defs_used.get_mut(i) {
            set.insert(key.clone());
        }
        let Some(entry) = self.forges.get_mut(i) else {
            return SpecState::Unknown;
        };
        if let Some(s) = entry.definitions.get(&key) {
            return *s;
        }
        if entry.blocked_until.is_some_and(|t| t > now) {
            return kept();
        }
        report.forge_calls = report.forge_calls.saturating_add(1);
        let state = match entry.client.repo_file(&slug, head, path).await {
            Ok(FileRead::Found(bytes)) => spec_state(&decl.type_, &bytes),
            Ok(FileRead::Absent | FileRead::TooLarge) => SpecState::Unreadable,
            Err(f) => {
                if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report.errors.push(format!(
                        "definition {} of {}:{slug}: {m}",
                        path.as_str(),
                        entry.view.id
                    ));
                }
                if let Some(f) = poll.failed.get_mut(i) {
                    *f = true;
                }
                return kept();
            }
        };
        entry.definitions.insert(key, state);
        state
    }
}
