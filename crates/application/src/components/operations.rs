//! The Exploitation tab in the projects pass (RFC 0008 phase 5): one
//! `CatalogOperations` per confirmed project of a team namespace, holding
//! the link of its supervision (ClickStack), built from `dashboard_url`
//! and never called. Read like the Build tab: the owning team, then what
//! `tabs.operations` says, never wider than the project (threat T2). A
//! brick has one only where its Build may be (decision V1). Feature off:
//! every one is swept, and its rights (§6.6).

use std::collections::BTreeSet;

use catalog_api::{
    CatalogOperationsStatus, Condition, TAB_OPERATIONS, TabTarget, TargetKind, tab_object_name,
};
use catalog_domain::build::{tab_access, wider_warning};
use catalog_domain::interfaces::dashboard_url;

use super::{BuildView, BuildWant, ComponentPass, ComponentReport, ComponentStore, ComponentView};

/// `[features.operations]` and the `[catalog]` key it reads (RFC 0008 §4.1).
#[derive(Clone, Debug)]
pub struct OperationsSettings {
    /// `https://…{component}…`, checked at start.
    pub dashboard_url: String,
    pub public_namespace: String,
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
}

/// The Exploitation of one project, before the pass decides on its copy
/// and rights.
pub(super) struct ProjectOperations {
    pub want: Option<OperationsWant>,
    pub public: bool,
    pub teams: Vec<String>,
    pub warning: Option<Condition>,
}

fn status(settings: &OperationsSettings, component: &str) -> CatalogOperationsStatus {
    CatalogOperationsStatus {
        dashboard_url: dashboard_url(&settings.dashboard_url, component),
    }
}

/// The `CatalogOperations` of a confirmed project of `team`: its link, the
/// teams `tabs.operations` lets in, and the warning for those it cannot.
pub(super) fn project(
    c: &ComponentView,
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
            status: status(settings, &c.name),
            owner: Some((c.name.clone(), c.uid.clone())),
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
    Some(OperationsWant {
        namespace: settings.public_namespace.clone(),
        name,
        target: want.target.clone(),
        status: want.status.clone(),
        owner: None,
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
            status: status(settings, &b.target.name),
            owner: None,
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
