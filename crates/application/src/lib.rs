//! Operator use cases over the domain ports. Phase 1: the catalog pass of
//! the `argocd` source and the index heartbeat (RFC 0007 §5.4). Phase 2:
//! the declared projects (`components`).

pub mod components;
pub mod self_service;
pub mod technologies;
pub mod usage;

use std::collections::BTreeSet;
use std::future::Future;

use catalog_api::{CatalogIndex, Source};
use catalog_domain::{ApplicationView, ArgocdSettings, Brick, Placement, brick};
use jiff::Timestamp;

/// A port failed; the adapter's error, as text (it never carries a secret:
/// the operator holds none in phase 1).
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct PortError(pub String);

/// The Argo CD Applications.
pub trait ApplicationSource {
    fn list(&self) -> impl Future<Output = Result<Vec<ApplicationView>, PortError>> + Send;
}

/// The catalog in the apiserver.
pub trait CatalogStore {
    fn apply(&self, brick: &Brick) -> impl Future<Output = Result<(), PortError>> + Send;
    /// The bricks this operator wrote for `source`, in both namespaces.
    fn existing(
        &self,
        source: Source,
    ) -> impl Future<Output = Result<Vec<(Placement, String)>, PortError>> + Send;
    fn delete(
        &self,
        placement: Placement,
        name: &str,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    /// Namespaces labelled `platform.weebo.io/team`.
    fn team_namespaces(&self) -> impl Future<Output = Result<Vec<String>, PortError>> + Send;
    fn read_index(&self) -> impl Future<Output = Result<Option<CatalogIndex>, PortError>> + Send;
    fn write_index(
        &self,
        index: &CatalogIndex,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// What one pass did; errors are reported, the pass goes on.
#[derive(Debug, Default)]
pub struct PassReport {
    pub source_ok: bool,
    pub index_written: bool,
    pub errors: Vec<String>,
}

pub struct CatalogPass<A, C> {
    source: A,
    store: C,
    settings: ArgocdSettings,
    index: Option<CatalogIndex>,
    resync_seconds: u64,
    retired: Vec<String>,
}

impl<A: ApplicationSource, C: CatalogStore> CatalogPass<A, C> {
    pub fn new(source: A, store: C, settings: ArgocdSettings, resync_seconds: u64) -> Self {
        Self {
            source,
            store,
            settings,
            index: None,
            resync_seconds,
            retired: Vec::new(),
        }
    }

    /// A source switched off: its beat is removed from the index, so its
    /// readers tell « off » from « late » (RFC 0009 §4.1: `longhorn`).
    #[must_use]
    pub fn without_beat(mut self, source: &str) -> Self {
        self.retired.push(source.to_owned());
        self
    }

    /// One pass: the Applications become bricks, bricks whose Application is
    /// gone (or moved between public and unclaimed) are deleted, then the
    /// index is written with this source's beat, and the beats of the
    /// other sources and forges that succeeded (`beats`). A failed source
    /// keeps its previous beat, so the portal's banner tells the truth.
    pub async fn run(&mut self, now: Timestamp, beats: &[String]) -> PassReport {
        let apps = self.source.list().await;
        self.run_listed(now, beats, apps).await
    }

    /// The Applications, listed once per pass and shared with the projects
    /// pass (their facets, RFC 0008 phase 1) before [`Self::run_listed`].
    pub async fn applications(&self) -> Result<Vec<ApplicationView>, PortError> {
        self.source.list().await
    }

    pub fn settings(&self) -> &ArgocdSettings {
        &self.settings
    }

    /// [`Self::run`] with the Applications already listed.
    pub async fn run_listed(
        &mut self,
        now: Timestamp,
        beats: &[String],
        apps: Result<Vec<ApplicationView>, PortError>,
    ) -> PassReport {
        let mut report = PassReport::default();
        let mut index = match self.index.take() {
            Some(index) => index,
            // First pass: start from what is published, to keep the beats
            // of a source that fails right after a restart.
            None => self
                .store
                .read_index()
                .await
                .unwrap_or_else(|e| {
                    report.errors.push(format!("reading the index: {e}"));
                    None
                })
                .unwrap_or_default(),
        };
        index.resync_seconds = self.resync_seconds;

        match self.sync_bricks(apps, &mut report).await {
            Ok(()) => {
                report.source_ok = true;
                index
                    .heartbeat
                    .insert(Source::Argocd.as_str().to_owned(), now);
            }
            Err(e) => report.errors.push(format!("source argocd: {e}")),
        }
        for beat in beats {
            index.heartbeat.insert(beat.clone(), now);
        }
        for source in &self.retired {
            index.heartbeat.remove(source);
        }
        match self.store.team_namespaces().await {
            Ok(mut teams) => {
                teams.sort();
                index.team_namespaces = teams;
            }
            Err(e) => report.errors.push(format!("team namespaces: {e}")),
        }
        match self.store.write_index(&index).await {
            Ok(()) => report.index_written = true,
            Err(e) => report.errors.push(format!("writing the index: {e}")),
        }
        self.index = Some(index);
        report
    }

    async fn sync_bricks(
        &self,
        apps: Result<Vec<ApplicationView>, PortError>,
        report: &mut PassReport,
    ) -> Result<(), PortError> {
        let apps = apps?;
        let bricks: Vec<Brick> = apps.iter().map(|a| brick(a, &self.settings)).collect();
        let wanted: BTreeSet<(Placement, &str)> = bricks
            .iter()
            .map(|b| (b.placement, b.name.as_str()))
            .collect();
        for b in &bricks {
            if let Err(e) = self.store.apply(b).await {
                report.errors.push(format!("applying {}: {e}", b.name));
            }
        }
        for (placement, name) in self.store.existing(Source::Argocd).await? {
            if !wanted.contains(&(placement, name.as_str()))
                && let Err(e) = self.store.delete(placement, &name).await
            {
                report.errors.push(format!("deleting {name}: {e}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use catalog_api::LABEL_VISIBILITY;

    use super::*;

    #[derive(Default)]
    struct FakeStore {
        bricks: Mutex<BTreeMap<(Placement, String), Brick>>,
        index: Mutex<Option<CatalogIndex>>,
    }

    impl CatalogStore for &FakeStore {
        async fn apply(&self, brick: &Brick) -> Result<(), PortError> {
            self.bricks
                .lock()
                .unwrap()
                .insert((brick.placement, brick.name.clone()), brick.clone());
            Ok(())
        }
        async fn existing(&self, _: Source) -> Result<Vec<(Placement, String)>, PortError> {
            Ok(self.bricks.lock().unwrap().keys().cloned().collect())
        }
        async fn delete(&self, placement: Placement, name: &str) -> Result<(), PortError> {
            self.bricks
                .lock()
                .unwrap()
                .remove(&(placement, name.to_owned()));
            Ok(())
        }
        async fn team_namespaces(&self) -> Result<Vec<String>, PortError> {
            Ok(vec!["team-weebo".into()])
        }
        async fn read_index(&self) -> Result<Option<CatalogIndex>, PortError> {
            Ok(self.index.lock().unwrap().clone())
        }
        async fn write_index(&self, index: &CatalogIndex) -> Result<(), PortError> {
            *self.index.lock().unwrap() = Some(index.clone());
            Ok(())
        }
    }

    struct Apps(Mutex<Result<Vec<ApplicationView>, String>>);

    impl ApplicationSource for &Apps {
        async fn list(&self) -> Result<Vec<ApplicationView>, PortError> {
            self.0.lock().unwrap().clone().map_err(PortError)
        }
    }

    fn app(name: &str, public: bool) -> ApplicationView {
        let mut labels = BTreeMap::new();
        if public {
            labels.insert(LABEL_VISIBILITY.to_owned(), "public".to_owned());
        }
        ApplicationView {
            name: name.into(),
            namespace: "argocd".into(),
            repo_urls: Vec::new(),
            project: None,
            labels,
            sync: None,
            health: None,
        }
    }

    fn settings() -> ArgocdSettings {
        ArgocdSettings {
            namespace: "argocd".into(),
            url: "https://argo.weebo.poc".into(),
        }
    }

    fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[tokio::test]
    async fn a_pass_writes_bricks_prunes_the_gone_and_beats() {
        let store = FakeStore::default();
        let apps = Apps(Mutex::new(Ok(vec![
            app("auth", true),
            app("che-user-x", false),
        ])));
        let mut pass = CatalogPass::new(&apps, &store, settings(), 600);
        let report = pass.run(at("2026-11-29T21:00:00Z"), &[]).await;
        assert!(report.source_ok && report.index_written, "{report:?}");
        assert_eq!(store.bricks.lock().unwrap().len(), 2);

        // auth loses its label, che-user-x disappears.
        *apps.0.lock().unwrap() = Ok(vec![app("auth", false)]);
        pass.run(at("2026-11-29T21:10:00Z"), &[]).await;
        let keys: Vec<_> = store.bricks.lock().unwrap().keys().cloned().collect();
        assert_eq!(keys, vec![(Placement::Unclaimed, "auth".to_owned())]);
        let index = store.index.lock().unwrap().clone().unwrap();
        assert_eq!(index.heartbeat["argocd"], at("2026-11-29T21:10:00Z"));
        assert_eq!(index.team_namespaces, vec!["team-weebo".to_owned()]);
        assert_eq!(index.resync_seconds, 600);
    }

    /// RFC 0009 §4.1: a source switched off loses its beat.
    #[tokio::test]
    async fn a_retired_source_loses_its_beat() {
        let store = FakeStore::default();
        let mut index = CatalogIndex::default();
        index
            .heartbeat
            .insert("longhorn".into(), at("2026-11-29T21:00:00Z"));
        *store.index.lock().unwrap() = Some(index);
        let apps = Apps(Mutex::new(Ok(vec![])));
        let mut pass = CatalogPass::new(&apps, &store, settings(), 600).without_beat("longhorn");
        pass.run(at("2026-11-29T21:10:00Z"), &[]).await;
        let index = store.index.lock().unwrap().clone().unwrap();
        assert!(!index.heartbeat.contains_key("longhorn"));
        assert!(index.heartbeat.contains_key("argocd"));
    }

    /// A failing source keeps its old beat (the banner then shows), even
    /// across a restart, and nothing is pruned on a failed listing.
    #[tokio::test]
    async fn a_failed_source_keeps_its_previous_beat() {
        let store = FakeStore::default();
        let apps = Apps(Mutex::new(Ok(vec![app("auth", true)])));
        CatalogPass::new(&apps, &store, settings(), 600)
            .run(at("2026-11-29T21:00:00Z"), &[])
            .await;

        *apps.0.lock().unwrap() = Err("no Application CRD".into());
        let mut restarted = CatalogPass::new(&apps, &store, settings(), 600);
        let report = restarted.run(at("2026-11-29T22:00:00Z"), &[]).await;
        assert!(!report.source_ok && report.index_written);
        let index = store.index.lock().unwrap().clone().unwrap();
        assert_eq!(index.heartbeat["argocd"], at("2026-11-29T21:00:00Z"));
        assert!(index.is_stale(at("2026-11-29T22:00:00Z")));
        assert_eq!(store.bricks.lock().unwrap().len(), 1);
    }
}
