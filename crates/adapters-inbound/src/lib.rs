//! Operator inbound adapter (phase 1): the resync loop that drives the
//! catalog pass. The `argocd` source is polled, not watched: one pass per
//! `resync`, the heartbeat's own cadence (RFC 0007 §5.4).

use std::sync::Arc;
use std::time::{Duration, Instant};

use catalog_api::Source;
use catalog_application::alerts::{AlertSource, read_all};
use catalog_application::components::{
    ComponentPass, ComponentStore, Forge, MirrorSource, ObjectSource, ObjectsRead, RouteSource,
};
use catalog_application::self_service::{OfferStore, OffersPass};
use catalog_application::technologies::EolSource;
use catalog_application::usage::{UsagePass, UsageStore};
use catalog_application::{ApplicationSource, CatalogPass, CatalogStore};
use jiff::Timestamp;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge, Histogram};
use weebo_kit_runtime::{Health, Shutdown};

/// Health component name of the pass.
pub const COMPONENT: &str = "catalog-pass";

/// `weebo_catalog_pass_total{pass,result}`,
/// `weebo_catalog_pass_duration_seconds{pass}`,
/// `weebo_catalog_selfservice_offers{state}` (RFC 0010 §10.1), and the
/// counts of RFC 0007 and 0008 §10.1 (`components`, `grants`, `checks`,
/// `eol_up`, `eol_last_sync_seconds`). No-ops until
/// the kit's telemetry installs a provider (`WEEBO_METRICS_ADDR` or OTLP).
struct PassMetrics {
    source_up: Gauge<u64>,
    alert_up: Gauge<u64>,
    alerts_firing: Gauge<u64>,
    alerts_unmatched: Gauge<u64>,
    total: Counter<u64>,
    duration: Histogram<f64>,
    offers: Gauge<u64>,
    ready_delay: Histogram<f64>,
    components: Gauge<u64>,
    grants: Gauge<u64>,
    checks: Gauge<u64>,
    /// Every check name recorded once: a name gone from every project
    /// falls to 0 instead of keeping its last count.
    check_names: std::collections::BTreeSet<String>,
    eol_up: Gauge<u64>,
    eol_last_sync: Gauge<f64>,
    deployments: Gauge<u64>,
    changelog_reads: Counter<u64>,
    plugin_up: Gauge<u64>,
    plugin_refused: Counter<u64>,
}

impl PassMetrics {
    fn new() -> Self {
        let meter = opentelemetry::global::meter("catalog-operator");
        Self {
            // RFC 0007 §10.1 `catalog_source_up` and `catalog_forge_up` in
            // one: `source` is a beat of the configuration (a forge's id,
            // argocd, a brick source, longhorn, self-service, alerts:<id>).
            source_up: meter
                .u64_gauge("weebo_catalog_source_up")
                .with_description("1 when the source answered this pass")
                .build(),
            // RFC 0019 §10.1: `source` is a configured id, 8 at most.
            alert_up: meter
                .u64_gauge("weebo_catalog_alert_source_up")
                .with_description("1 when the alert source answered this pass")
                .build(),
            alerts_firing: meter
                .u64_gauge("weebo_catalog_alerts_firing")
                .with_description("Firing alerts attached, by source and severity")
                .build(),
            alerts_unmatched: meter
                .u64_gauge("weebo_catalog_alerts_unmatched")
                .with_description("Alerts of a source attached to no component")
                .build(),
            // The Prometheus exporter adds `_total` and the unit itself.
            total: meter
                .u64_counter("weebo_catalog_pass")
                .with_description("Passes of the catalog operator, by pass and result")
                .build(),
            duration: meter
                .f64_histogram("weebo_catalog_pass_duration")
                .with_description("Duration of a pass")
                .with_unit("s")
                .with_boundaries(weebo_kit_runtime::metrics::DURATION_BUCKETS.to_vec())
                .build(),
            offers: meter
                .u64_gauge("weebo_catalog_selfservice_offers")
                .with_description("(offer, team) pairs of the self-service, by state")
                .build(),
            // RFC 0012 §10.1: no label, a duration says nothing of who.
            ready_delay: meter
                .f64_histogram("weebo_catalog_component_ready_delay")
                .with_description("From a project's creation to its first confirmation")
                .with_unit("s")
                .with_boundaries(vec![60.0, 300.0, 600.0, 1800.0, 3600.0, 14400.0, 86400.0])
                .build(),
            // RFC 0007 §10.1 and RFC 0008 §10.1: counts, never a project's name.
            components: meter
                .u64_gauge("weebo_catalog_components")
                .with_description("Declared projects, by readiness")
                .build(),
            grants: meter
                .u64_gauge("weebo_catalog_grants")
                .with_description("RoleBindings the operator keeps in the team namespaces")
                .build(),
            checks: meter
                .u64_gauge("weebo_catalog_checks")
                .with_description("Projects per check and value")
                .build(),
            check_names: std::collections::BTreeSet::new(),
            eol_up: meter
                .u64_gauge("weebo_catalog_eol_up")
                .with_description("1 when the last read of the end-of-life source answered")
                .build(),
            eol_last_sync: meter
                .f64_gauge("weebo_catalog_eol_last_sync")
                .with_description("Unix time of the last answer of the end-of-life source")
                .with_unit("s")
                .build(),
            // RFC 0017 §10.1: a closed set of states, never a name.
            deployments: meter
                .u64_gauge("weebo_catalog_deployments")
                .with_description("Argo CD Applications of the projects, by deployment state")
                .build(),
            // RFC 0017 §10.1: `result` is read, cached, absent or unreadable.
            changelog_reads: meter
                .u64_counter("weebo_catalog_changelog_reads")
                .with_description("CHANGELOG.md looked up at a deployed commit, by result")
                .build(),
            // RFC 0020 §6.9: `plugin` is an id of the registry, a closed set.
            plugin_up: meter
                .u64_gauge("weebo_plugin_up")
                .with_description("1 when the plugin answered every project of the last pass")
                .build(),
            plugin_refused: meter
                .u64_counter("weebo_plugin_refused")
                .with_description("What a plugin gave and the registry refused, by reason")
                .build(),
        }
    }

    /// What the projects pass counted (RFC 0007 and 0008 §10.1).
    fn components(&mut self, r: &catalog_application::components::ComponentReport) {
        use catalog_api::CheckValue;
        for (id, p) in &r.plugins {
            self.plugin_up
                .record(u64::from(p.up), &[KeyValue::new("plugin", id.clone())]);
            for (reason, n) in &p.refused {
                self.plugin_refused.add(
                    *n,
                    &[
                        KeyValue::new("plugin", id.clone()),
                        KeyValue::new("reason", *reason),
                    ],
                );
            }
        }
        if let Some((ready, not)) = r.ready {
            for (n, word) in [(ready, "true"), (not, "false")] {
                self.components.record(n, &[KeyValue::new("ready", word)]);
            }
            self.check_names
                .extend(r.checks.keys().map(|(name, _)| name.clone()));
            for name in &self.check_names {
                for (value, word) in [
                    (CheckValue::Todo, "todo"),
                    (CheckValue::Watch, "watch"),
                    (CheckValue::Unknown, "unknown"),
                    (CheckValue::Ok, "ok"),
                ] {
                    let n = r.checks.get(&(name.clone(), value)).copied().unwrap_or(0);
                    self.checks.record(
                        n,
                        &[
                            KeyValue::new("check", name.clone()),
                            KeyValue::new("value", word),
                        ],
                    );
                }
            }
        }
        if let Some(n) = r.grants {
            self.grants.record(n, &[]);
        }
        if let Some(counts) = &r.deployments {
            use catalog_api::DeployState;
            for (state, word) in [
                (DeployState::UpToDate, "up_to_date"),
                (DeployState::Behind, "behind"),
                (DeployState::NotComparable, "not_comparable"),
                (DeployState::Unknown, "unknown"),
            ] {
                let n = counts.get(&state).copied().unwrap_or(0);
                self.deployments.record(n, &[KeyValue::new("state", word)]);
            }
        }
        for (result, n) in &r.changelog_reads {
            self.changelog_reads
                .add(*n, &[KeyValue::new("result", *result)]);
        }
        if let Some((up, last)) = r.eol {
            self.eol_up.record(u64::from(up), &[]);
            if let Some(at) = last {
                self.eol_last_sync
                    .record(at.as_millisecond() as f64 / 1000.0, &[]);
            }
        }
    }

    fn alerts(&self, reports: &[catalog_application::components::AlertSourceReport]) {
        use catalog_application::alerts::AlertSeverity;
        for r in reports {
            let source = KeyValue::new("source", r.id.clone());
            self.alert_up
                .record(u64::from(r.up), std::slice::from_ref(&source));
            self.alerts_unmatched
                .record(r.unmatched, std::slice::from_ref(&source));
            for (severity, word) in [
                (AlertSeverity::Critical, "critical"),
                (AlertSeverity::Warning, "warning"),
                (AlertSeverity::Info, "info"),
                (AlertSeverity::Unknown, "unknown"),
            ] {
                let n = r.firing.get(&severity).copied().unwrap_or(0);
                self.alerts_firing
                    .record(n, &[source.clone(), KeyValue::new("severity", word)]);
            }
        }
    }

    fn record(&self, pass: &'static str, ok: bool, since: Instant) {
        let result = if ok { "success" } else { "error" };
        let attrs = [KeyValue::new("pass", pass), KeyValue::new("result", result)];
        self.total.add(1, &attrs);
        self.duration
            .record(since.elapsed().as_secs_f64(), &attrs[..1]);
    }
}

/// Runs a pass now, then every `every`, until `shutdown`: the projects
/// first (phase 2, when forges are configured), then the bricks and the
/// index, with the beats of the projects' sources and forges, and of
/// `longhorn` when the `WorkspaceUsage` pass read its sources (RFC 0009
/// §6.2; off, that pass sweeps every `WorkspaceUsage`). The CRs of the
/// other bricks (`objects`, RFC 0007 phase 4) are listed once per pass for
/// the projects, each source beating when its list succeeded; so are the
/// `IngressRoute`s when `[features.interfaces]` is on (RFC 0008 phase 4).
/// The offers pass (RFC 0010 §6.1) beats `self-service`; off, it sweeps.
/// Ready after
/// the first pass that wrote the index; live while passes keep succeeding.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per source the loop drives; a struct would only rename them"
)]
pub async fn run<A, C, S, F, M, E, U, O, R, P, G, L>(
    mut pass: CatalogPass<A, C>,
    mut components: Option<ComponentPass<S, F, M, E>>,
    alert_sources: Vec<(String, Arc<L>)>,
    wake: Arc<tokio::sync::Notify>,
    objects: Vec<O>,
    routes: Option<R>,
    usage: UsagePass<U>,
    offers: OffersPass<P, G>,
    every: Duration,
    health: Arc<Health>,
    shutdown: Shutdown,
) where
    A: ApplicationSource,
    C: CatalogStore,
    S: ComponentStore,
    F: Forge,
    M: MirrorSource,
    E: EolSource,
    U: UsageStore,
    O: ObjectSource,
    R: RouteSource,
    P: OfferStore,
    G: Forge,
    L: AlertSource,
{
    let mut ticker = tokio::time::interval(every);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let stop = shutdown.wait();
    tokio::pin!(stop);
    let mut metrics = PassMetrics::new();
    loop {
        tokio::select! {
            () = &mut stop => return,
            _ = ticker.tick() => {}
            // RFC 0019 §5.2: the alerts webhook, at most once a minute.
            () = wake.notified() => {
                tracing::info!(reason = "webhook", "pass started");
                ticker.reset();
            }
        }
        let now = Timestamp::now();
        let started = Instant::now();
        let mut beats = Vec::new();
        // Listed once: the bricks and the projects' facets share it.
        let apps = pass.applications().await;
        if let Some(c) = components.as_mut() {
            let deployments = apps.as_ref().ok().map(|a| (a.as_slice(), pass.settings()));
            let mut listed = ObjectsRead::new();
            for o in &objects {
                let list = match o.list().await {
                    Ok(list) => Some(list),
                    Err(error) => {
                        tracing::warn!(%error, source = o.source().as_str(), "objects list");
                        None
                    }
                };
                listed.insert(o.source(), list);
            }
            let routes_listed = match &routes {
                Some(r) => match r.list().await {
                    Ok(list) => Some(list),
                    Err(error) => {
                        tracing::warn!(%error, "ingressroutes list");
                        None
                    }
                },
                None => None,
            };
            // RFC 0019 §4.2: every source in parallel, 15 s at most.
            if !alert_sources.is_empty() {
                c.set_alert_reads(read_all(&alert_sources).await);
            }
            let r = c
                .run_full(now, deployments, &listed, routes_listed.as_deref())
                .await;
            metrics.alerts(&r.alerts);
            metrics.components(&r);
            for error in &r.errors {
                tracing::warn!(%error, "components pass");
            }
            metrics.record("components", r.errors.is_empty(), started);
            for delay in &r.ready_delays {
                metrics.ready_delay.record(*delay, &[]);
            }
            tracing::info!(
                forge_calls = r.forge_calls,
                errors = r.errors.len(),
                "components pass done"
            );
            beats = r.beats;
            beats.extend(
                listed
                    .iter()
                    .filter(|(_, l)| l.is_some())
                    .map(|(s, _)| s.as_str().to_owned()),
            );
        }
        let usage_started = Instant::now();
        let u = usage.run().await;
        metrics.record("usage", u.errors.is_empty(), usage_started);
        for error in &u.errors {
            tracing::warn!(%error, "workspace usage pass");
        }
        if u.writes > 0 || u.deletes > 0 {
            tracing::info!(
                writes = u.writes,
                deletes = u.deletes,
                "workspace usage pass done"
            );
        }
        if u.beat {
            beats.push(catalog_application::usage::BEAT.to_owned());
        }
        let offers_started = Instant::now();
        let s = offers.run(now).await;
        metrics.record("offers", s.errors.is_empty(), offers_started);
        for error in &s.errors {
            tracing::warn!(%error, "offers pass");
        }
        if s.writes > 0 || s.deletes > 0 {
            tracing::info!(writes = s.writes, deletes = s.deletes, "offers pass done");
        }
        if s.beat {
            tracing::info!(
                catalog_selfservice_offers_open = s.open,
                catalog_selfservice_offers_closed = s.closed,
                "self-service offers"
            );
            for (state, n) in [("open", s.open), ("closed", s.closed)] {
                metrics
                    .offers
                    .record(n as u64, &[KeyValue::new("state", state)]);
            }
            beats.push(catalog_application::self_service::BEAT.to_owned());
        }
        let report = pass.run_listed(now, &beats, apps).await;
        for (source, up) in sources_up(pass.configured_beats(), &beats, report.source_ok) {
            metrics
                .source_up
                .record(u64::from(up), &[KeyValue::new("source", source)]);
        }
        // The whole tick: the one an alert on a late catalog watches.
        metrics.record("catalog", report.source_ok && report.index_written, started);
        for error in &report.errors {
            tracing::warn!(%error, "catalog pass");
        }
        if report.source_ok && report.index_written {
            health.ok(COMPONENT);
            health.set_ready(true);
        } else {
            health.failed(COMPONENT, report.errors.join("; "));
        }
        tracing::info!(
            source_ok = report.source_ok,
            index_written = report.index_written,
            errors = report.errors.len(),
            "catalog pass done"
        );
    }
}

/// Each configured source and whether it answered this pass: in `beats`,
/// or `argocd` when the Applications were read.
fn sources_up<'a>(
    configured: impl Iterator<Item = &'a String>,
    beats: &[String],
    argocd_ok: bool,
) -> Vec<(String, bool)> {
    configured
        .map(|s| {
            let up = beats.contains(s) || (s == Source::Argocd.as_str() && argocd_ok);
            (s.clone(), up)
        })
        .collect()
}

#[cfg(test)]
mod source_up_tests {
    use super::sources_up;

    #[test]
    fn a_source_is_up_when_it_beat_this_pass() {
        let configured = ["argocd", "forgejo", "github", "longhorn"].map(String::from);
        let beats = ["forgejo".to_owned()];
        assert_eq!(
            sources_up(configured.iter(), &beats, true),
            [
                ("argocd".to_owned(), true),
                ("forgejo".to_owned(), true),
                ("github".to_owned(), false),
                ("longhorn".to_owned(), false),
            ]
        );
        assert!(
            !sources_up(configured.iter(), &[], false)[0].1,
            "argocd unread"
        );
    }
}
