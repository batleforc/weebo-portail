//! Operator inbound adapter (phase 1): the resync loop that drives the
//! catalog pass. The `argocd` source is polled, not watched: one pass per
//! `resync`, the heartbeat's own cadence (RFC 0007 §5.4).

use std::sync::Arc;
use std::time::Duration;

use catalog_application::{ApplicationSource, CatalogPass, CatalogStore};
use jiff::Timestamp;
use weebo_kit_runtime::{Health, Shutdown};

/// Health component name of the pass.
pub const COMPONENT: &str = "catalog-pass";

/// Runs a pass now, then every `every`, until `shutdown`. Ready after the
/// first pass that wrote the index; live while passes keep succeeding.
pub async fn run<A: ApplicationSource, C: CatalogStore>(
    mut pass: CatalogPass<A, C>,
    every: Duration,
    health: Arc<Health>,
    shutdown: Shutdown,
) {
    let mut ticker = tokio::time::interval(every);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let stop = shutdown.wait();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            _ = ticker.tick() => {}
        }
        let report = pass.run(Timestamp::now()).await;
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
