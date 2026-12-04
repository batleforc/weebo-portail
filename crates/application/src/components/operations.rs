//! The Exploitation tab in the projects pass (RFC 0008 phase 5): one
//! `CatalogOperations` per confirmed project of a team namespace, holding
//! the links of its tools, built from the configured templates (RFC 0018)
//! and never called. Read like the Build tab: the owning team, then what
//! `tabs.operations` says, never wider than the project (threat T2). A
//! brick has one only where its Build may be (decision V1). Feature off:
//! every one is swept, and its rights (§6.6).

use std::collections::BTreeSet;

use catalog_api::{
    CatalogOperationsStatus, Change, ComponentStatus, Condition, OperationsLink, Source,
    TAB_OPERATIONS, TabTarget, TargetKind, tab_object_name,
};
use catalog_domain::build::{tab_access, wider_warning};
use catalog_domain::operations::{MAX_LINKS, Vars, link};

use super::{BuildView, BuildWant, ComponentPass, ComponentReport, ComponentStore, ComponentView};

/// `[features.operations]` and the `[catalog]` key it reads (RFC 0008 §4.1).
#[derive(Clone, Debug)]
pub struct OperationsSettings {
    /// `(title, template)` in the configuration's order, checked at start
    /// (RFC 0018 §4.3); the deprecated `dashboard_url` is the first one.
    pub links: Vec<(String, String)>,
    pub public_namespace: String,
    /// The installed CRD knows `status.links` (RFC 0018 §6.2). Without it
    /// only `dashboard_url` is written: a field the apiserver prunes would
    /// make every pass rewrite every object.
    pub crd_links: bool,
    /// RFC 0017 §4.1 `changelog` (on by default), and the installed CRD
    /// knows `status.changes`: what changed is read and written.
    pub changelog: bool,
}

/// A `CatalogOperations` to write: like a [`BuildWant`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationsWant {
    pub namespace: String,
    pub name: String,
    pub target: TabTarget,
    pub status: CatalogOperationsStatus,
    /// `(name, uid)` of the `Component` it belongs to, same namespace.
    pub owner: Option<(String, String)>,
    /// RFC 0017 T2: the `changes` a public copy may carry, those whose
    /// location was read public this pass.
    pub public_changes: Vec<Change>,
}

/// The Exploitation of one project, before the pass decides on its copy
/// and rights.
pub(super) struct ProjectOperations {
    pub want: Option<OperationsWant>,
    pub public: bool,
    pub teams: Vec<String>,
    pub warning: Option<Condition>,
}

fn status(settings: &OperationsSettings, vars: &Vars<'_>) -> CatalogOperationsStatus {
    let links: Vec<OperationsLink> = settings
        .links
        .iter()
        .take(MAX_LINKS)
        .filter_map(|(title, template)| {
            let url = link(template, vars);
            if url.is_none() {
                // The normal case (a brick has no `{namespace}`): no warning.
                tracing::debug!(title, component = vars.component, "operations link dropped");
            }
            Some(OperationsLink {
                title: title.clone(),
                url: url?,
            })
        })
        .collect();
    CatalogOperationsStatus {
        // RFC 0018 §4.4: the first link built, for clients of the 0.8 series.
        dashboard_url: links.first().map(|l| l.url.clone()),
        links: if settings.crd_links {
            links
        } else {
            Vec::new()
        },
        ..CatalogOperationsStatus::default()
    }
}

/// What a project's links are filled with (RFC 0018 §4.2).
fn project_vars<'a>(c: &'a ComponentView, status: &'a ComponentStatus) -> Vars<'a> {
    let mut argocd = status.facets.iter().filter(|f| f.source == Source::Argocd);
    let argocd_app = match (argocd.next(), argocd.next()) {
        (Some(only), None) => Some(only.name.as_str()),
        _ => None,
    };
    Vars {
        component: Some(&c.name),
        namespace: Some(&c.namespace),
        team: status.team.as_deref(),
        system: status.descriptor.as_ref().and_then(|d| d.system.as_deref()),
        argocd_app,
        repo: status
            .locations
            .iter()
            .find(|l| l.confirmed)
            .map(|l| l.slug.as_str()),
    }
}

/// The `CatalogOperations` of a confirmed project of `team`: its link, the
/// teams `tabs.operations` lets in, and the warning for those it cannot.
pub(super) fn project(
    c: &ComponentView,
    current: &ComponentStatus,
    team: &str,
    known: &BTreeSet<String>,
    settings: &OperationsSettings,
) -> ProjectOperations {
    let access = tab_access(&c.spec, team, known, TAB_OPERATIONS);
    ProjectOperations {
        want: tab_object_name(TargetKind::Component, &c.name).map(|name| OperationsWant {
            namespace: c.namespace.clone(),
            name,
            target: TabTarget {
                kind: TargetKind::Component,
                namespace: c.namespace.clone(),
                name: c.name.clone(),
            },
            status: status(settings, &project_vars(c, current)),
            owner: Some((c.name.clone(), c.uid.clone())),
            public_changes: Vec::new(),
        }),
        public: access.public,
        teams: access.teams,
        warning: wider_warning(TAB_OPERATIONS, &access.wider),
    }
}

/// The copy of a public tab in `catalog-public`: `component.<namespace>.<name>`.
pub(super) fn public_copy(
    want: &OperationsWant,
    settings: &OperationsSettings,
) -> Option<OperationsWant> {
    let name = tab_object_name(
        TargetKind::Component,
        &format!("{}.{}", want.target.namespace, want.target.name),
    )?;
    // Field by field, never `..` (RFC 0017 §6.2): a new field is kept
    // out of the public copy until someone decides otherwise.
    let s = &want.status;
    let status = CatalogOperationsStatus {
        dashboard_url: s.dashboard_url.clone(),
        links: s.links.clone(),
        // RFC 0019 decision 11, T11: a public tab never publishes its alerts.
        alerts: Vec::new(),
        alerts_truncated: 0,
        alerts_unmatched: 0,
        alert_conditions: Vec::new(),
        // RFC 0017 T2: only what a location read public this pass gave.
        changes: want.public_changes.clone(),
        change_conditions: Vec::new(),
    };
    Some(OperationsWant {
        namespace: settings.public_namespace.clone(),
        name,
        target: want.target.clone(),
        status,
        owner: None,
        public_changes: Vec::new(),
    })
}

/// The Exploitation of each brick whose Build is written this pass, next
/// to it (its owner's namespace, or `catalog-platform`).
pub(super) fn bricks(builds: &[BuildWant], settings: &OperationsSettings) -> Vec<OperationsWant> {
    builds
        .iter()
        .filter(|b| b.target.kind == TargetKind::Resource)
        .map(|b| OperationsWant {
            namespace: b.namespace.clone(),
            name: b.name.clone(),
            target: b.target.clone(),
            // RFC 0018 §4.2: a brick knows its Application's name only.
            status: status(
                settings,
                &Vars {
                    component: Some(&b.target.name),
                    argocd_app: Some(&b.target.name),
                    ..Vars::default()
                },
            ),
            owner: None,
            public_changes: Vec::new(),
        })
        .collect()
}

impl<S: ComponentStore, F, M, E> ComponentPass<S, F, M, E> {
    /// Writes the wanted `CatalogOperations` whose status changed, and
    /// deletes every other one this operator wrote (feature off: all of
    /// them). A failed listing deletes nothing; a pass that is not
    /// `complete` keeps the bricks' (see `sweep_builds`).
    pub(super) async fn sweep_operations(
        &self,
        wanted: &[OperationsWant],
        existing: Option<&[BuildView<CatalogOperationsStatus>]>,
        complete: bool,
        report: &mut ComponentReport,
    ) {
        // RFC 0019 §4.2: with the alerts on, a failed listing cannot give
        // back the previous alerts; writing now would empty them and reset
        // their 24 h. Nothing is written this pass.
        if self.alerts.is_some() && existing.is_none() {
            return;
        }
        for w in wanted {
            let same = existing.is_some_and(|all| {
                all.iter().any(|e| {
                    e.namespace == w.namespace
                        && e.name == w.name
                        && e.status.as_ref() == Some(&w.status)
                })
            });
            if !same && let Err(e) = self.store.apply_operations(w).await {
                report.errors.push(format!(
                    "catalog operations {}/{}: {e}",
                    w.namespace, w.name
                ));
            }
        }
        for e in existing
            .into_iter()
            .flatten()
            .filter(|e| complete || !super::is_brick(&e.name))
        {
            if !wanted
                .iter()
                .any(|w| w.namespace == e.namespace && w.name == e.name)
                && let Err(err) = self.store.delete_operations(&e.namespace, &e.name).await
            {
                report.errors.push(format!(
                    "sweeping catalog operations {}/{}: {err}",
                    e.namespace, e.name
                ));
            }
        }
    }
}
