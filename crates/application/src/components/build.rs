//! The Build tab in the projects pass (RFC 0008 phase 3): one
//! `CatalogBuild` per confirmed project and per brick whose repository is
//! confirmed (decision V1), its statuses read at each poll on the location
//! that decides, its checks through [`StatusWriter`], and the sweep of
//! whatever is no longer wanted (§6.6, §6.P.15).

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{
    BuildHead, CatalogBuildStatus, CommitStatus, Condition, LABEL_VISIBILITY, LocationRef,
    ResourceStatus, TAB_BUILD, TabTarget, TargetKind, reason, tab_object_name,
};
use catalog_domain::ApplicationView;
use catalog_domain::build::{
    BrickBuild, BuildChecks, BuildFacts, StatusWriter, brick_build, build_status, classify,
    parse_answers, tab_access, wider_warning,
};
use catalog_domain::component::{LocationRead, team_of};
use catalog_domain::slug::Slug;
use jiff::Timestamp;

use super::{
    BuildWant, ComponentPass, ComponentReport, ComponentStore, ComponentView, Forge, ForgeFailure,
    MirrorSource, NamespaceView, Poll, failure,
};
use crate::technologies::EolSource;

/// `[features.build]` and the `[catalog]` keys it reads (RFC 0008 §4.1).
#[derive(Clone, Debug)]
pub struct BuildSettings {
    /// A status whose name holds one of these words is a lint (non-empty).
    pub lint_contexts: Vec<String>,
    pub public_namespace: String,
    pub unclaimed_namespace: String,
    /// Where the Build of a global brick is written (`catalog-platform`).
    pub platform_namespace: String,
    /// The `AppProject`s whose global bricks have a Build; empty: none.
    pub platform_projects: Vec<String>,
}

/// What the forge said of a commit's statuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum StatusRead {
    Read(Vec<CommitStatus>),
    /// `403` without a quota: `ForgePermissionMissing`.
    Forbidden,
}

/// What a pass knows of the Builds written before.
pub(super) struct Ctx<'a> {
    pub previous: &'a BTreeMap<(String, String), CatalogBuildStatus>,
    pub now: Timestamp,
}

/// The Build of one project, before the pass decides on its copy and rights.
pub(super) struct ProjectBuild {
    pub want: BuildWant,
    /// Read this pass: its checks are the writer's. Otherwise the previous
    /// status is kept whole.
    pub fresh: bool,
    pub public: bool,
    /// Teams granted a read of this tab by name (never wider than the project).
    pub teams: Vec<String>,
    pub warning: Option<Condition>,
}

enum Fresh {
    Facts(BuildFacts),
    Forbidden,
    Kept,
}

/// The status of a Build from what was read; `true` when it is fresh.
fn status_of(
    fresh: Fresh,
    previous: Option<&CatalogBuildStatus>,
    writer: &mut StatusWriter,
) -> (CatalogBuildStatus, bool) {
    match fresh {
        Fresh::Facts(f) => {
            writer.write(&BuildChecks, &f);
            (build_status(Some(&f), Vec::new(), false), true)
        }
        Fresh::Forbidden => (build_status(None, Vec::new(), true), true),
        Fresh::Kept => (previous.cloned().unwrap_or_default(), false),
    }
}

/// The copy of a public tab in `catalog-public`, named
/// `component.<namespace>.<name>` (RFC 0008 §6.1); none past 253 characters.
pub(super) fn public_copy(want: &BuildWant, settings: Option<&BuildSettings>) -> Option<BuildWant> {
    let settings = settings?;
    let name = tab_object_name(
        TargetKind::Component,
        &format!("{}.{}", want.target.namespace, want.target.name),
    )?;
    Some(BuildWant {
        namespace: settings.public_namespace.clone(),
        name,
        target: want.target.clone(),
        status: want.status.clone(),
        owner: None,
    })
}

impl<S: ComponentStore, F: Forge, M: MirrorSource, E: EolSource> ComponentPass<S, F, M, E> {
    /// The Build of a confirmed project: its statuses at the head of its
    /// first location (the one that decides), `ci` and `lint` through
    /// `writer`, and who reads it (`tabs.build`).
    #[expect(
        clippy::too_many_arguments,
        reason = "the pass's own state, split out of run_with: grouping it would be a struct for one call"
    )]
    pub(super) async fn project_build(
        &mut self,
        c: &ComponentView,
        team: &str,
        known: &BTreeSet<String>,
        reads: &BTreeMap<LocationRef, LocationRead>,
        ctx: &Ctx<'_>,
        poll: &mut Poll,
        report: &mut ComponentReport,
        writer: &mut StatusWriter,
    ) -> Option<ProjectBuild> {
        let lint = self.build.as_ref()?.lint_contexts.clone();
        let name = tab_object_name(TargetKind::Component, &c.name)?;
        let access = tab_access(&c.spec, team, known, TAB_BUILD);
        let first = c.spec.locations.first()?;
        let fresh = match reads.get(first) {
            Some(LocationRead::Confirmed {
                meta,
                head: Some(head),
                ..
            }) => {
                let branch = meta.default_branch.clone();
                let head = head.clone();
                self.fresh(first, &branch, &head, &lint, ctx.now, poll, report)
                    .await
            }
            _ => Fresh::Kept,
        };
        let previous = ctx.previous.get(&(c.namespace.clone(), name.clone()));
        let (status, fresh) = status_of(fresh, previous, writer);
        Some(ProjectBuild {
            want: BuildWant {
                namespace: c.namespace.clone(),
                name,
                target: TabTarget {
                    kind: TargetKind::Component,
                    namespace: c.namespace.clone(),
                    name: c.name.clone(),
                },
                status,
                owner: Some((c.name.clone(), c.uid.clone())),
            },
            fresh,
            public: access.public,
            teams: access.teams,
            warning: wider_warning(TAB_BUILD, &access.wider),
        })
    }

    /// The statuses of `loc` at `head`, from the cache between two polls.
    #[expect(
        clippy::too_many_arguments,
        reason = "the pass's own state, split out of run_with"
    )]
    async fn fresh(
        &mut self,
        loc: &LocationRef,
        branch: &str,
        head: &str,
        lint: &[String],
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Fresh {
        let (Some(i), Ok(slug)) = (
            self.forges.iter().position(|f| f.view.id == loc.forge),
            Slug::parse(&loc.slug),
        ) else {
            return Fresh::Kept;
        };
        let key = (slug.to_string(), head.to_owned());
        if let Some(set) = poll.statuses_used.get_mut(i) {
            set.insert(key.clone());
        }
        let due = poll.due.get(i).copied().unwrap_or(true);
        let Some(entry) = self.forges.get_mut(i) else {
            return Fresh::Kept;
        };
        let cached = entry.statuses.get(&key).cloned();
        let read = match cached {
            Some(r) if !due => Some(r),
            _ if entry.blocked_until.is_some_and(|t| t > now) => cached,
            _ => {
                report.forge_calls = report.forge_calls.saturating_add(1);
                let answer = match entry.client.commit_statuses(&slug, head).await {
                    Ok(bodies) => parse_answers(&bodies, &entry.view.host)
                        .map_err(|e| ForgeFailure::Unreachable(e.to_string())),
                    Err(f) => Err(f),
                };
                match answer {
                    Ok(s) => Some(StatusRead::Read(s)),
                    Err(ForgeFailure::Forbidden) => Some(StatusRead::Forbidden),
                    Err(f) => {
                        if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                            report
                                .errors
                                .push(format!("statuses of {}:{slug}: {m}", entry.view.id));
                        }
                        if let Some(f) = poll.failed.get_mut(i) {
                            *f = true;
                        }
                        cached
                    }
                }
            }
        };
        if let (Some(r), Some(entry)) = (&read, self.forges.get_mut(i)) {
            entry.statuses.insert(key, r.clone());
        }
        match read {
            Some(StatusRead::Read(mut statuses)) => {
                classify(&mut statuses, lint);
                Fresh::Facts(BuildFacts {
                    head: BuildHead {
                        branch: branch.to_owned(),
                        commit: head.to_owned(),
                    },
                    statuses,
                })
            }
            Some(StatusRead::Forbidden) => Fresh::Forbidden,
            None => Fresh::Kept,
        }
    }

    /// The default branch and head of a global brick's repository (no team
    /// to confirm, RFC 0008 §4.2), from the cache between two polls.
    async fn global_head(
        &mut self,
        loc: &LocationRef,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Option<(String, String)> {
        let i = self.forges.iter().position(|f| f.view.id == loc.forge)?;
        let slug = Slug::parse(&loc.slug).ok()?;
        let key = slug.to_string();
        if let Some(set) = poll.heads_used.get_mut(i) {
            set.insert(key.clone());
        }
        let due = poll.due.get(i).copied().unwrap_or(true);
        let entry = self.forges.get_mut(i)?;
        let cached = entry.heads.get(&key).cloned();
        if (cached.is_some() && !due) || entry.blocked_until.is_some_and(|t| t > now) {
            return cached;
        }
        report.forge_calls = report.forge_calls.saturating_add(2);
        let read = match entry.client.repo(&slug).await {
            Ok(meta) => entry
                .client
                .head(&slug, &meta.default_branch)
                .await
                .map(|h| (meta.default_branch, h.commit)),
            Err(f) => Err(f),
        };
        match read {
            Ok(r) => {
                entry.heads.insert(key, r.clone());
                Some(r)
            }
            Err(f) => {
                if let LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report
                        .errors
                        .push(format!("head of {}:{slug}: {m}", entry.view.id));
                }
                if let Some(f) = poll.failed.get_mut(i) {
                    *f = true;
                }
                cached
            }
        }
    }

    /// The Builds of the bricks (RFC 0008 §4.2, decision V1, threat T14).
    /// A brick labelled for a team is read only once its repository's
    /// descriptor names that team: otherwise no status call, no Build, and
    /// `OwnerNotConfirmed` on its `Resource`. A global brick needs a
    /// platform `AppProject`.
    pub(super) async fn brick_builds(
        &mut self,
        apps: &[ApplicationView],
        namespaces: &[NamespaceView],
        ctx: &Ctx<'_>,
        poll: &mut Poll,
        report: &mut ComponentReport,
        builds: &mut Vec<BuildWant>,
    ) {
        let Some(settings) = self.build.clone() else {
            return;
        };
        let views: Vec<_> = self.forges.iter().map(|f| f.view.clone()).collect();
        let resources = match self.store.resources().await {
            Ok(r) => r,
            Err(e) => {
                report.errors.push(format!("resources: {e}"));
                Vec::new()
            }
        };
        for app in apps {
            let resource_ns =
                if app.labels.get(LABEL_VISIBILITY).map(String::as_str) == Some("public") {
                    &settings.public_namespace
                } else {
                    &settings.unclaimed_namespace
                };
            let Some(name) = tab_object_name(TargetKind::Resource, &app.name) else {
                continue;
            };
            let target = TabTarget {
                kind: TargetKind::Resource,
                namespace: resource_ns.clone(),
                name: app.name.clone(),
            };
            // `Some(w)`: the brick's warning is now `w`; `None`: kept.
            let mut warning: Option<Option<Condition>> = Some(None);
            let (place, head) = match brick_build(app, &views, &settings.platform_projects) {
                Some(BrickBuild::Team { team, location }) => {
                    let place = namespaces
                        .iter()
                        .find(|n| team_of(&n.labels) == Some(team.as_str()))
                        .map(|n| n.name.clone());
                    let mut reads = BTreeMap::new();
                    if let Ok(slug) = Slug::parse(&location.slug) {
                        self.read_all(
                            &[(location.clone(), slug)],
                            &team,
                            ctx.now,
                            poll,
                            report,
                            &mut reads,
                        )
                        .await;
                    }
                    let head = match reads.get(&location) {
                        Some(LocationRead::Confirmed {
                            meta,
                            head: Some(head),
                            ..
                        }) => Some((meta.default_branch.clone(), head.clone())),
                        Some(LocationRead::NotConfirmed(m) | LocationRead::Invalid(m)) => {
                            warning = Some(Some(Condition {
                                type_: reason::OWNER_NOT_CONFIRMED.into(),
                                status: "True".into(),
                                reason: reason::OWNER_NOT_CONFIRMED.into(),
                                message: format!("no Build: {m}").chars().take(1024).collect(),
                                last_transition_time: None,
                            }));
                            None
                        }
                        _ => {
                            warning = None;
                            None
                        }
                    };
                    // Refused: nothing, not even the last state.
                    if matches!(warning, Some(Some(_))) {
                        (None, None)
                    } else {
                        (place.map(|p| (p, location)), head)
                    }
                }
                Some(BrickBuild::Global { location }) => {
                    let head = self.global_head(&location, ctx.now, poll, report).await;
                    (Some((settings.platform_namespace.clone(), location)), head)
                }
                None => (None, None),
            };
            if let Some((ns, location)) = place {
                let fresh = match head {
                    Some((branch, head)) => {
                        self.fresh(
                            &location,
                            &branch,
                            &head,
                            &settings.lint_contexts,
                            ctx.now,
                            poll,
                            report,
                        )
                        .await
                    }
                    None => Fresh::Kept,
                };
                let previous = ctx.previous.get(&(ns.clone(), name.clone()));
                // Never read and nothing to keep: no object.
                if matches!(fresh, Fresh::Kept) && previous.is_none() {
                    continue;
                }
                let mut writer = StatusWriter::default();
                let (mut status, fresh) = status_of(fresh, previous, &mut writer);
                if fresh {
                    status.checks = writer.into_parts().1;
                }
                builds.push(BuildWant {
                    namespace: ns,
                    name,
                    target,
                    status,
                    owner: None,
                });
            }
            if let (Some(w), Some(r)) = (warning, resources.iter().find(|r| r.name == app.name)) {
                let wanted = ResourceStatus {
                    conditions: w.into_iter().collect(),
                };
                if r.status.clone().unwrap_or_default() != wanted
                    && let Err(e) = self
                        .store
                        .write_resource_status(&r.namespace, &r.name, &wanted)
                        .await
                {
                    report
                        .errors
                        .push(format!("status of brick {}: {e}", r.name));
                }
            }
        }
    }

    /// Writes the wanted Builds whose status changed, and deletes every
    /// other one this operator wrote (feature off: all of them, §6.6). A
    /// failed listing deletes nothing; a pass that is not `complete` (the
    /// Applications were not read: no brick's Build) keeps the bricks'.
    pub(super) async fn sweep_builds(
        &self,
        builds: &[BuildWant],
        existing: Option<&[super::BuildView]>,
        complete: bool,
        report: &mut ComponentReport,
    ) {
        for b in builds {
            let same = existing.is_some_and(|all| {
                all.iter().any(|e| {
                    e.namespace == b.namespace
                        && e.name == b.name
                        && e.status.as_ref() == Some(&b.status)
                })
            });
            if !same && let Err(e) = self.store.apply_build(b).await {
                report
                    .errors
                    .push(format!("catalog build {}/{}: {e}", b.namespace, b.name));
            }
        }
        for e in existing
            .into_iter()
            .flatten()
            .filter(|e| complete || !super::is_brick(&e.name))
        {
            if !builds
                .iter()
                .any(|b| b.namespace == e.namespace && b.name == e.name)
                && let Err(err) = self.store.delete_build(&e.namespace, &e.name).await
            {
                report.errors.push(format!(
                    "sweeping catalog build {}/{}: {err}",
                    e.namespace, e.name
                ));
            }
        }
    }
}
