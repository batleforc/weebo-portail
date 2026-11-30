//! The `offers` pass (RFC 0010 §6.1, phase 1), modelled on the usage pass:
//! at each `resync`, every offer of the configuration becomes one
//! `SelfServiceOffer`, its status saying per team whether it is open; an
//! error is a warning, never a change of the operator's health; a status is
//! written only when it changes. Reads: **one** list of the `AppProject`s
//! in `argocd`, a `get` of each offer's CRD (its schema copied, decision
//! 17), the named `*NamespacePolicy` kinds one by one, and the `protected`
//! of each team repository's branch through the forge's read client. Off,
//! every `SelfServiceOffer` is swept; a pass that read the teams and the
//! `AppProject`s beats `self-service`.

use std::collections::BTreeMap;
use std::future::Future;

use catalog_api::self_service::{
    MAX_TEAMS, OfferKind, OfferTeam, SOURCE_SELF_SERVICE, SelfServiceOfferSpec,
    SelfServiceOfferStatus, TeamRepo, reason,
};
use catalog_api::{Condition, READY};
use catalog_domain::self_service::{
    AppProjectView, Read, check_offers, dns_label, policy_rules, team_state,
};
use catalog_domain::slug::Slug;
use jiff::Timestamp;
use serde_json::Value;

use crate::PortError;
use crate::components::{Forge, ForgeFailure};

/// The heartbeat key of this pass.
pub const BEAT: &str = SOURCE_SELF_SERVICE;

/// A CRD as the pass keeps it: `version/generation`, and the schema of
/// the offer's version.
#[derive(Clone, Debug, PartialEq)]
pub struct CrdView {
    pub version_key: String,
    pub schema: Value,
}

/// The apiserver, with the operator's account: reads, and nothing written
/// but its own kind (RFC 0010 §7.2).
pub trait OfferStore {
    /// The teams: the `platform.weebo.io/team` of each team namespace.
    fn teams(&self) -> impl Future<Output = Result<Vec<String>, PortError>> + Send;
    /// Every `AppProject` of the Argo CD namespace, in one list.
    fn app_projects(&self) -> impl Future<Output = Result<Vec<AppProjectView>, PortError>> + Send;
    /// The CRD `<plural>.<group>` at `version`; `None`: not installed (or
    /// without that version).
    fn crd(
        &self,
        kind: &OfferKind,
    ) -> impl Future<Output = Result<Option<CrdView>, PortError>> + Send;
    /// Every object of a `*NamespacePolicy` kind; `None`: its CRD is not
    /// installed (no policy). Any other error is an error (`Unknown`).
    fn policies(
        &self,
        kind: &OfferKind,
    ) -> impl Future<Output = Result<Option<Vec<Value>>, PortError>> + Send;
    /// The `SelfServiceOffer`s this operator wrote, by name.
    fn offers(
        &self,
    ) -> impl Future<
        Output = Result<
            BTreeMap<String, (SelfServiceOfferSpec, Option<SelfServiceOfferStatus>)>,
            PortError,
        >,
    > + Send;
    fn write(
        &self,
        spec: &SelfServiceOfferSpec,
        status: &SelfServiceOfferStatus,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete(&self, name: &str) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// Where the team repositories are: `{team}/platform` on the forge whose
/// read client is `client`, branch `branch` (RFC 0010 §4.1).
pub struct TeamRepos<F> {
    pub client: F,
    pub template: String,
    pub branch: String,
}

/// What one pass did; errors are reported, the pass goes on.
#[derive(Debug, Default)]
pub struct OffersReport {
    pub beat: bool,
    pub writes: usize,
    pub deletes: usize,
    pub errors: Vec<String>,
    /// Open `(offer, team)` pairs, closed ones (metrics, RFC 0010 §10.1).
    pub open: usize,
    pub closed: usize,
}

pub struct OffersPass<S, F> {
    store: S,
    offers: Vec<SelfServiceOfferSpec>,
    enabled: bool,
    repos: Option<TeamRepos<F>>,
}

fn ready(ok: bool, reason: &str, message: String) -> Condition {
    Condition {
        type_: READY.to_owned(),
        status: if ok { "True" } else { "False" }.to_owned(),
        reason: reason.to_owned(),
        message: message.chars().take(1024).collect(),
        last_transition_time: None,
    }
}

impl<S: OfferStore, F: Forge> OffersPass<S, F> {
    pub fn new(
        store: S,
        offers: Vec<SelfServiceOfferSpec>,
        enabled: bool,
        repos: Option<TeamRepos<F>>,
    ) -> Self {
        Self {
            store,
            offers,
            enabled,
            repos,
        }
    }

    pub async fn run(&self, now: Timestamp) -> OffersReport {
        let mut report = OffersReport::default();
        let existing = match self.store.offers().await {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(format!("selfserviceoffers: {e}"));
                return report;
            }
        };
        let wanted = if self.enabled {
            match self.wanted(&mut report).await {
                Some(w) => w,
                // Teams unread: keep what is written, the beat ages.
                None => return report,
            }
        } else {
            BTreeMap::new()
        };
        for (name, (spec, mut status)) in wanted {
            let same = existing.get(&name).is_some_and(|(s, old)| {
                let mut old = old.clone().unwrap_or_default();
                old.observed_at = None;
                *s == spec && old == status
            });
            if same {
                continue;
            }
            status.observed_at = Some(now.to_string());
            match self.store.write(&spec, &status).await {
                Ok(()) => report.writes = report.writes.saturating_add(1),
                Err(e) => report.errors.push(format!("writing offer {name}: {e}")),
            }
        }
        for name in existing.keys() {
            if self.enabled && self.offers.iter().any(|o| &o.id == name) {
                continue;
            }
            match self.store.delete(name).await {
                Ok(()) => report.deletes = report.deletes.saturating_add(1),
                Err(e) => report.errors.push(format!("deleting offer {name}: {e}")),
            }
        }
        report
    }

    /// Each offer and the status it should have; `None` when the teams
    /// could not be listed.
    async fn wanted(
        &self,
        report: &mut OffersReport,
    ) -> Option<BTreeMap<String, (SelfServiceOfferSpec, SelfServiceOfferStatus)>> {
        let mut teams = match self.store.teams().await {
            Ok(t) => t,
            Err(e) => {
                report.errors.push(format!("teams: {e}"));
                return None;
            }
        };
        teams.sort();
        teams.dedup();
        teams.truncate(MAX_TEAMS);
        let projects = match self.store.app_projects().await {
            Ok(p) => Some(p),
            Err(e) => {
                report.errors.push(format!("appprojects: {e}"));
                None
            }
        };
        report.beat = projects.is_some();
        let refused: BTreeMap<String, String> = check_offers(&self.offers).into_iter().collect();
        // No offer reaches the team rows: no forge call.
        let protection = if self.offers.iter().any(|o| !refused.contains_key(&o.id)) {
            self.protection(&teams).await
        } else {
            BTreeMap::new()
        };
        let mut out = BTreeMap::new();
        for o in &self.offers {
            // Its name is its id: an id that is no object name is only logged.
            if !dns_label(&o.id) || out.contains_key(&o.id) {
                report
                    .errors
                    .push(format!("offer {:?}: not published", o.id));
                continue;
            }
            if let Some(why) = refused.get(&o.id) {
                report.errors.push(why.clone());
                let status = SelfServiceOfferStatus {
                    conditions: vec![ready(false, reason::INVALID_OFFER, why.clone())],
                    ..SelfServiceOfferStatus::default()
                };
                out.insert(o.id.clone(), (o.clone(), status));
                continue;
            }
            let (crd, schema) = match self.store.crd(&o.kind).await {
                Ok(Some(c)) => (Read::Found(()), Some(c)),
                Ok(None) => (Read::Missing, None),
                Err(e) => {
                    report.errors.push(format!("CRD of offer {}: {e}", o.id));
                    (Read::Unknown, None)
                }
            };
            let policy = match &o.policy {
                None => Read::Missing,
                Some(p) => match self.store.policies(p).await {
                    Ok(Some(list)) => Read::Found((p.kind.clone(), policy_rules(&list))),
                    Ok(None) => Read::Missing,
                    Err(e) => {
                        report
                            .errors
                            .push(format!("{} of offer {}: {e}", p.kind, o.id));
                        Read::Unknown
                    }
                },
            };
            let team_rows: Vec<OfferTeam> = teams
                .iter()
                .map(|t| {
                    let (open, why) = team_state(
                        t,
                        &o.kind.group,
                        &o.kind.kind,
                        projects.as_deref(),
                        &crd,
                        &policy,
                    );
                    OfferTeam {
                        team: t.clone(),
                        open,
                        reason: why.to_owned(),
                        team_repo: TeamRepo {
                            protected: protection.get(t).copied().flatten(),
                        },
                    }
                })
                .collect();
            let open = team_rows.iter().filter(|t| t.open).count();
            let closed = team_rows.len().saturating_sub(open);
            report.open = report.open.saturating_add(open);
            report.closed = report.closed.saturating_add(closed);
            let status = SelfServiceOfferStatus {
                conditions: vec![ready(true, catalog_api::reason::READY, String::new())],
                observed_at: None,
                crd_version: schema.as_ref().map(|c| c.version_key.clone()),
                schema: schema.map(|c| c.schema),
                open: u32::try_from(open).unwrap_or(u32::MAX),
                closed: u32::try_from(closed).unwrap_or(u32::MAX),
                teams: team_rows,
            };
            out.insert(o.id.clone(), (o.clone(), status));
        }
        Some(out)
    }

    /// The `protected` of each team repository's branch: one `GET
    /// branches/{b}` per team per pass (RFC 0010 §10.3); `None` without an
    /// answer.
    async fn protection(&self, teams: &[String]) -> BTreeMap<String, Option<bool>> {
        let Some(r) = &self.repos else {
            return BTreeMap::new();
        };
        let mut out = BTreeMap::new();
        let mut down = false;
        for t in teams {
            let protected = match Slug::parse(&r.template.replace("{team}", t)) {
                Ok(slug) if !down => match r.client.head(&slug, &r.branch).await {
                    Ok(h) => h.protected,
                    // The other teams would each wait the forge's timeout.
                    Err(ForgeFailure::Down(_)) => {
                        down = true;
                        None
                    }
                    Err(_) => None,
                },
                _ => None,
            };
            out.insert(t.clone(), protected);
        }
        out
    }
}

#[cfg(test)]
mod tests;
