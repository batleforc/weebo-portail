//! The declared projects (RFC 0007 phase 2): each `Component` of a team
//! namespace gets its status from its forges, each team namespace gets its
//! read rights, and the mirrors no team declared land in
//! `catalog-unclaimed`.
//!
//! A forge is read at its own cadence (`poll`), never more: between two
//! polls the answers come from a cache. A location first seen between two
//! polls (a new declaration) is read once, then waits for the next poll.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use catalog_api::{
    CheckSummary, ComponentSpec, ComponentStatus, LABEL_ORIGIN, LABEL_WORKSPACE_NAMESPACE,
    LocationRef, SOURCE_FORGEJO_CR,
};
use catalog_domain::component::{
    Confirmation, ForgeView, LocationRead, MirrorView, NamespaceGrants, RepoMeta, UserView,
    allowed, confirm, discovered, evaluate, grants, team_of,
};
use catalog_domain::deploy::{argocd_check, argocd_facets};
use catalog_domain::slug::Slug;
use catalog_domain::{ApplicationView, ArgocdSettings};
use jiff::{SignedDuration, Timestamp};

use crate::PortError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamespaceView {
    pub name: String,
    pub labels: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentView {
    pub namespace: String,
    pub name: String,
    pub uid: String,
    pub labels: BTreeMap<String, String>,
    pub spec: ComponentSpec,
    pub status: Option<ComponentStatus>,
}

/// The catalog's projects and rights in the apiserver.
pub trait ComponentStore {
    fn namespaces(&self) -> impl Future<Output = Result<Vec<NamespaceView>, PortError>> + Send;
    fn components(&self) -> impl Future<Output = Result<Vec<ComponentView>, PortError>> + Send;
    fn write_status(
        &self,
        component: &ComponentView,
        status: &ComponentStatus,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn users(&self) -> impl Future<Output = Result<Vec<UserView>, PortError>> + Send;
    fn teams(&self) -> impl Future<Output = Result<BTreeSet<String>, PortError>> + Send;
    /// Makes the operator's Roles and RoleBindings of `namespace` exactly
    /// `grants`: applies what is missing, deletes the rest. `owners` maps a
    /// shared component to its uid (owner reference, same namespace).
    fn apply_grants(
        &self,
        namespace: &str,
        grants: &NamespaceGrants,
        owners: &BTreeMap<String, String>,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// Names of the discovered `Component`s of `catalog-unclaimed`.
    fn discovered(&self) -> impl Future<Output = Result<Vec<String>, PortError>> + Send;
    fn apply_discovered(
        &self,
        name: &str,
        spec: &ComponentSpec,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete_discovered(&self, name: &str) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// Why a forge gave no useful answer. Never carries a credential: an HTTP
/// code or a transport class only (threat T10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForgeFailure {
    /// `404`/`401` on the repository, `3xx`, `5xx`, timeout, transport.
    Unreachable(String),
    /// `429`, or `403` with an exhausted quota: wait, then retry.
    Quota { retry_after_secs: Option<u64> },
}

/// The `catalog-info.yaml` of a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRead {
    Absent,
    Found(Vec<u8>),
    TooLarge,
}

/// One forge, read only (threat T11): three `GET`s, nothing else.
pub trait Forge {
    fn repo(&self, slug: &Slug) -> impl Future<Output = Result<RepoMeta, ForgeFailure>> + Send;
    fn descriptor(
        &self,
        slug: &Slug,
        branch: &str,
    ) -> impl Future<Output = Result<FileRead, ForgeFailure>> + Send;
    fn head(
        &self,
        slug: &Slug,
        branch: &str,
    ) -> impl Future<Output = Result<String, ForgeFailure>> + Send;
}

/// The `forgejo-cr` source: the `ForgejoRepository` objects.
pub trait MirrorSource {
    fn list(&self) -> impl Future<Output = Result<Vec<MirrorView>, PortError>> + Send;
}

/// A configured forge and its cache.
pub struct ForgeEntry<F> {
    pub view: ForgeView,
    pub client: F,
    pub poll: SignedDuration,
    last_poll: Option<Timestamp>,
    /// Set on a quota answer: no call before.
    blocked_until: Option<Timestamp>,
    /// `(slug, team)` → answer of the current poll.
    cache: BTreeMap<(String, String), LocationRead>,
    /// The last finished poll had no failure: the forge beats.
    healthy: bool,
}

impl<F> ForgeEntry<F> {
    pub fn new(view: ForgeView, client: F, poll: SignedDuration) -> Self {
        Self {
            view,
            client,
            poll,
            last_poll: None,
            blocked_until: None,
            cache: BTreeMap::new(),
            healthy: false,
        }
    }
}

/// The mirrors source and the forge id its repositories live on.
pub struct Mirrors<M> {
    pub source: M,
    pub forge: String,
}

#[derive(Debug, Default)]
pub struct ComponentReport {
    /// Sources and forges that beat this pass (`forgejo-cr`, forge ids).
    pub beats: Vec<String>,
    pub errors: Vec<String>,
    /// Forge calls made (the cadence is checked on it).
    pub forge_calls: usize,
}

pub struct ComponentPass<S, F, M> {
    store: S,
    forges: Vec<ForgeEntry<F>>,
    mirrors: Option<Mirrors<M>>,
}

fn quota_wait(poll: SignedDuration, retry: Option<u64>) -> SignedDuration {
    retry
        .and_then(|s| i64::try_from(s).ok())
        .map_or(poll, SignedDuration::from_secs)
}

/// Transition times survive while a condition keeps its status.
fn carry_times(new: &mut ComponentStatus, old: Option<&ComponentStatus>, now: Timestamp) {
    for c in &mut new.conditions {
        let kept = old
            .and_then(|o| {
                o.conditions
                    .iter()
                    .find(|p| p.type_ == c.type_ && p.status == c.status)
            })
            .and_then(|p| p.last_transition_time.clone());
        c.last_transition_time = Some(kept.unwrap_or_else(|| now.to_string()));
    }
}

impl<S: ComponentStore, F: Forge, M: MirrorSource> ComponentPass<S, F, M> {
    pub fn new(store: S, forges: Vec<ForgeEntry<F>>, mirrors: Option<Mirrors<M>>) -> Self {
        Self {
            store,
            forges,
            mirrors,
        }
    }

    /// A pass without the Argo CD Applications: facets and checks keep
    /// their last state.
    pub async fn run(&mut self, now: Timestamp) -> ComponentReport {
        self.run_with(now, None).await
    }

    /// A pass. `deployments` is what the `argocd` source listed this pass
    /// (RFC 0008 phase 1); `None` when it failed: the facets and checks
    /// read before are kept, like the last state of a forge.
    pub async fn run_with(
        &mut self,
        now: Timestamp,
        deployments: Option<(&[ApplicationView], &ArgocdSettings)>,
    ) -> ComponentReport {
        let mut report = ComponentReport::default();
        let due: Vec<bool> = self
            .forges
            .iter()
            .map(|f| f.last_poll.is_none_or(|t| now.duration_since(t) >= f.poll))
            .collect();
        let mut used: Vec<BTreeSet<(String, String)>> = vec![BTreeSet::new(); self.forges.len()];
        let mut failed = vec![false; self.forges.len()];

        let namespaces = match self.store.namespaces().await {
            Ok(n) => n,
            Err(e) => {
                report.errors.push(format!("namespaces: {e}"));
                return report;
            }
        };
        let labels: BTreeMap<&str, &BTreeMap<String, String>> = namespaces
            .iter()
            .map(|n| (n.name.as_str(), &n.labels))
            .collect();
        let teams = self.store.teams().await;
        let users = self.store.users().await;
        let known = match &teams {
            Ok(t) => t.clone(),
            Err(e) => {
                report.errors.push(format!("teams: {e}"));
                BTreeSet::new()
            }
        };
        let components = match self.store.components().await {
            Ok(c) => c,
            Err(e) => {
                report.errors.push(format!("components: {e}"));
                return report;
            }
        };
        let views: Vec<ForgeView> = self.forges.iter().map(|f| f.view.clone()).collect();

        let mut ready: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        let mut uids: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut declared: BTreeSet<(String, String)> = BTreeSet::new();
        for c in components
            .iter()
            .filter(|c| !c.labels.contains_key(LABEL_ORIGIN))
        {
            let team = labels.get(c.namespace.as_str()).and_then(|l| team_of(l));
            let mut reads: BTreeMap<LocationRef, LocationRead> = BTreeMap::new();
            if let Some(team) = team {
                declared.extend(
                    c.spec
                        .locations
                        .iter()
                        .map(|l| (l.forge.clone(), l.slug.to_lowercase())),
                );
                // Nothing is asked of a forge unless every location is allowed.
                let slugs: Option<Vec<Slug>> = c
                    .spec
                    .locations
                    .iter()
                    .map(|l| allowed(l, &views).ok())
                    .collect();
                if let Some(slugs) = slugs {
                    for (loc, slug) in c.spec.locations.iter().zip(slugs) {
                        let Some(i) = self.forges.iter().position(|f| f.view.id == loc.forge)
                        else {
                            continue;
                        };
                        let key = (slug.to_string(), team.to_owned());
                        // Read once per poll: a second declaration of the
                        // same repository in this pass reuses the answer.
                        let first_use = used.get_mut(i).is_some_and(|set| set.insert(key.clone()));
                        let fresh = first_use && due.get(i).copied().unwrap_or(true);
                        let Some(entry) = self.forges.get_mut(i) else {
                            continue;
                        };
                        let read = match entry.cache.get(&key) {
                            Some(r) if !fresh => Some(r.clone()),
                            _ => read_location(entry, &slug, team, now, &mut report).await,
                        };
                        if let Some(r) = read {
                            if matches!(r, LocationRead::Unreachable(_))
                                && let Some(f) = failed.get_mut(i)
                            {
                                *f = true;
                            }
                            entry.cache.insert(key, r.clone());
                            reads.insert(loc.clone(), r);
                        }
                    }
                }
            }
            let mut status = evaluate(
                &c.spec,
                team,
                &views,
                &known,
                |l| reads.get(l).cloned(),
                c.status.as_ref(),
            );
            // Only a confirmed project has facets and checks (RFC 0008 §4.2).
            if status.descriptor.is_some() {
                match deployments {
                    Some((apps, settings)) => {
                        status.facets = argocd_facets(
                            &c.namespace,
                            &c.name,
                            &status,
                            apps,
                            settings,
                            // The platform's, or the team's own namespace;
                            // never a workspace's (threat T13 of RFC 0007).
                            |ns| match labels.get(ns) {
                                Some(l) if !l.contains_key(LABEL_WORKSPACE_NAMESPACE) => {
                                    team_of(l).is_none_or(|t| Some(t) == team)
                                }
                                _ => false,
                            },
                        );
                        status.checks = argocd_check(&status.facets).into_iter().collect();
                    }
                    None => {
                        let old = c.status.clone().unwrap_or_default();
                        status.facets = old.facets;
                        status.checks = old.checks;
                    }
                }
                status.summary = CheckSummary::of(&status.checks);
            }
            carry_times(&mut status, c.status.as_ref(), now);
            if c.status.as_ref() != Some(&status)
                && let Err(e) = self.store.write_status(c, &status).await
            {
                report
                    .errors
                    .push(format!("status of {}/{}: {e}", c.namespace, c.name));
            }
            if status.ready().is_some_and(|r| r.status == "True") {
                ready
                    .entry(c.namespace.clone())
                    .or_default()
                    .push((c.name.clone(), c.spec.shared_with.clone()));
                uids.entry(c.namespace.clone())
                    .or_default()
                    .insert(c.name.clone(), c.uid.clone());
            }
        }

        // Rights change only on a complete picture: a failed listing of the
        // users or the teams must not empty them.
        match (&users, &teams) {
            (Ok(users), Ok(_)) => {
                for ns in &namespaces {
                    let Some(team) = team_of(&ns.labels) else {
                        continue;
                    };
                    let g = grants(
                        team,
                        ready.get(&ns.name).map_or(&[][..], Vec::as_slice),
                        users,
                        &known,
                    );
                    let owners = uids.remove(&ns.name).unwrap_or_default();
                    if let Err(e) = self.store.apply_grants(&ns.name, &g, &owners).await {
                        report.errors.push(format!("grants of {}: {e}", ns.name));
                    }
                }
            }
            (Err(e), _) => report
                .errors
                .push(format!("users: {e}; rights left unchanged")),
            (_, Err(_)) => report.errors.push("rights left unchanged (teams)".into()),
        }

        if let Some(m) = &self.mirrors {
            match m.source.list().await {
                Ok(mirrors) => {
                    let wanted = discovered(&m.forge, &mirrors, &declared);
                    let mut ok = true;
                    for (name, spec) in &wanted {
                        if let Err(e) = self.store.apply_discovered(name, spec).await {
                            ok = false;
                            report.errors.push(format!("discovered {name}: {e}"));
                        }
                    }
                    match self.store.discovered().await {
                        Ok(existing) => {
                            for name in existing {
                                if !wanted.iter().any(|(n, _)| *n == name)
                                    && let Err(e) = self.store.delete_discovered(&name).await
                                {
                                    report.errors.push(format!("deleting {name}: {e}"));
                                }
                            }
                        }
                        Err(e) => {
                            ok = false;
                            report.errors.push(format!("discovered: {e}"));
                        }
                    }
                    if ok {
                        report.beats.push(SOURCE_FORGEJO_CR.to_owned());
                    }
                }
                Err(e) => report
                    .errors
                    .push(format!("source {SOURCE_FORGEJO_CR}: {e}")),
            }
        }

        for (i, f) in self.forges.iter_mut().enumerate() {
            let set = used.get(i).cloned().unwrap_or_default();
            f.cache.retain(|k, _| set.contains(k));
            let had_failure = failed.get(i).copied().unwrap_or(false);
            if due.get(i).copied().unwrap_or(false) {
                f.last_poll = Some(now);
                f.healthy = !had_failure;
            } else if had_failure {
                f.healthy = false;
            }
            if f.healthy && f.blocked_until.is_none_or(|t| t <= now) {
                report.beats.push(f.view.id.clone());
            }
        }
        report
    }
}

fn failure(entry: &mut ForgeEntry<impl Forge>, now: Timestamp, f: ForgeFailure) -> LocationRead {
    match f {
        ForgeFailure::Unreachable(m) => LocationRead::Unreachable(m),
        ForgeFailure::Quota { retry_after_secs } => {
            let until = now
                .checked_add(quota_wait(entry.poll, retry_after_secs))
                .ok();
            entry.blocked_until = until;
            LocationRead::Unreachable("quota exhausted, waiting".into())
        }
    }
}

/// The answers of RFC 0007 §4.3: repository (its `404` is the forge's or
/// the access's), then the descriptor (its `404` is "not confirmed"), then
/// the head commit, **only once confirmed**. `None` while a quota waits.
async fn read_location<F: Forge>(
    entry: &mut ForgeEntry<F>,
    slug: &Slug,
    team: &str,
    now: Timestamp,
    report: &mut ComponentReport,
) -> Option<LocationRead> {
    if entry.blocked_until.is_some_and(|t| t > now) {
        return entry
            .cache
            .get(&(slug.to_string(), team.to_owned()))
            .cloned();
    }
    let label = format!("{}:{slug}", entry.view.id);
    report.forge_calls = report.forge_calls.saturating_add(1);
    let meta = match entry.client.repo(slug).await {
        Ok(m) => m,
        Err(f) => return Some(failure(entry, now, f)),
    };
    report.forge_calls = report.forge_calls.saturating_add(1);
    let file = match entry.client.descriptor(slug, &meta.default_branch).await {
        Ok(FileRead::Absent) => None,
        Ok(FileRead::Found(bytes)) => Some(bytes),
        Ok(FileRead::TooLarge) => {
            return Some(LocationRead::Invalid(format!(
                "catalog-info.yaml of {label}: larger than {} bytes",
                catalog_domain::descriptor::MAX_BYTES
            )));
        }
        Err(f) => return Some(failure(entry, now, f)),
    };
    Some(match confirm(file.as_deref(), team, &label) {
        Confirmation::NotConfirmed(m) => LocationRead::NotConfirmed(m),
        Confirmation::Invalid(m) => LocationRead::Invalid(m),
        Confirmation::Confirmed(descriptor) => {
            report.forge_calls = report.forge_calls.saturating_add(1);
            let head = match entry.client.head(slug, &meta.default_branch).await {
                Ok(h) => Some(h),
                Err(f) => return Some(failure(entry, now, f)),
            };
            LocationRead::Confirmed {
                descriptor,
                meta,
                head,
            }
        }
    })
}

#[cfg(test)]
mod tests;
