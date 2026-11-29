//! The `WorkspaceUsage` pass (RFC 0009 §6.2, phase 3): at each `resync`,
//! the Longhorn volumes and the quotas become one `WorkspaceUsage` per
//! workspace namespace, written only when it changes (V4); a namespace that
//! is no longer one loses it. Off: every `WorkspaceUsage` is swept (§13,
//! « retour arrière »). A pass that read both sources beats `longhorn`.

use std::collections::BTreeMap;
use std::future::Future;

use catalog_api::WorkspaceUsageStatus;
use catalog_domain::usage::{QuotaView, VolumeView, usages};

use crate::PortError;

/// The heartbeat key of this pass (`longhorn`).
pub const BEAT: &str = catalog_api::SOURCE_LONGHORN;

/// The apiserver, with the operator's account: it reads volumes and quotas,
/// and writes nothing but its own kind (threat T9).
pub trait UsageStore {
    /// Namespaces labelled `hardening.weebo.io/workspace-namespace: "true"`.
    fn workspace_namespaces(&self) -> impl Future<Output = Result<Vec<String>, PortError>> + Send;
    /// The Longhorn volumes bound to a PVC, already bounded by the domain.
    fn volumes(&self) -> impl Future<Output = Result<Vec<VolumeView>, PortError>> + Send;
    fn quotas(&self) -> impl Future<Output = Result<Vec<QuotaView>, PortError>> + Send;
    /// The `WorkspaceUsage`s this operator wrote, by namespace.
    fn usages(
        &self,
    ) -> impl Future<Output = Result<BTreeMap<String, Option<WorkspaceUsageStatus>>, PortError>> + Send;
    fn write(
        &self,
        namespace: &str,
        status: &WorkspaceUsageStatus,
    ) -> impl Future<Output = Result<(), PortError>> + Send;
    fn delete(&self, namespace: &str) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// What one pass did; errors are reported, the pass goes on.
#[derive(Debug, Default)]
pub struct UsageReport {
    /// Both sources were read: the `longhorn` beat.
    pub beat: bool,
    pub writes: usize,
    pub deletes: usize,
    pub errors: Vec<String>,
}

pub struct UsagePass<S> {
    store: S,
    enabled: bool,
}

impl<S: UsageStore> UsagePass<S> {
    pub fn new(store: S, enabled: bool) -> Self {
        Self { store, enabled }
    }

    pub async fn run(&self) -> UsageReport {
        let mut report = UsageReport::default();
        let existing = match self.store.usages().await {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(format!("workspace usages: {e}"));
                return report;
            }
        };
        let wanted = if self.enabled {
            match self.wanted().await {
                Ok(w) => {
                    report.beat = true;
                    w
                }
                // Sources unread: keep what is written, the beat ages and
                // the portal says « inconnu » past an hour (§10.2).
                Err(e) => {
                    report.errors.push(e.to_string());
                    return report;
                }
            }
        } else {
            BTreeMap::new()
        };
        for (ns, status) in &wanted {
            // An empty status may come back absent: the same thing.
            if existing
                .get(ns)
                .is_some_and(|s| s.clone().unwrap_or_default() == *status)
            {
                continue;
            }
            match self.store.write(ns, status).await {
                Ok(()) => report.writes = report.writes.saturating_add(1),
                Err(e) => report.errors.push(format!("writing usage in {ns}: {e}")),
            }
        }
        for ns in existing.keys().filter(|ns| !wanted.contains_key(*ns)) {
            match self.store.delete(ns).await {
                Ok(()) => report.deletes = report.deletes.saturating_add(1),
                Err(e) => report.errors.push(format!("deleting usage in {ns}: {e}")),
            }
        }
        report
    }

    async fn wanted(&self) -> Result<BTreeMap<String, WorkspaceUsageStatus>, PortError> {
        let namespaces = self.store.workspace_namespaces().await?;
        let volumes = self
            .store
            .volumes()
            .await
            .map_err(|e| PortError(format!("source longhorn: {e}")))?;
        let quotas = self
            .store
            .quotas()
            .await
            .map_err(|e| PortError(format!("resource quotas: {e}")))?;
        Ok(usages(&namespaces, &volumes, &quotas))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use catalog_domain::usage::quota;

    use super::*;

    #[derive(Default)]
    struct Fake {
        namespaces: Vec<String>,
        volumes: Option<Vec<VolumeView>>,
        written: Mutex<BTreeMap<String, Option<WorkspaceUsageStatus>>>,
        writes: Mutex<usize>,
    }

    impl UsageStore for &Fake {
        async fn workspace_namespaces(&self) -> Result<Vec<String>, PortError> {
            Ok(self.namespaces.clone())
        }
        async fn volumes(&self) -> Result<Vec<VolumeView>, PortError> {
            self.volumes
                .clone()
                .ok_or_else(|| PortError("no longhorn".into()))
        }
        async fn quotas(&self) -> Result<Vec<QuotaView>, PortError> {
            Ok(vec![quota("dev-ws-max", "pods", "0", "20").unwrap()])
        }
        async fn usages(
            &self,
        ) -> Result<BTreeMap<String, Option<WorkspaceUsageStatus>>, PortError> {
            Ok(self.written.lock().unwrap().clone())
        }
        async fn write(&self, ns: &str, s: &WorkspaceUsageStatus) -> Result<(), PortError> {
            let mut n = self.writes.lock().unwrap();
            *n = n.saturating_add(1);
            drop(n);
            self.written
                .lock()
                .unwrap()
                .insert(ns.to_owned(), Some(s.clone()));
            Ok(())
        }
        async fn delete(&self, ns: &str) -> Result<(), PortError> {
            self.written.lock().unwrap().remove(ns);
            Ok(())
        }
    }

    fn volume(allocated: u64) -> VolumeView {
        VolumeView {
            namespace: "dev-ws-max".into(),
            pvc: "storage-a".into(),
            size: 100,
            allocated,
        }
    }

    /// V4: written once, then only when it changes; the beat each time.
    #[tokio::test]
    async fn written_on_change_only() {
        let mut fake = Fake {
            namespaces: vec!["dev-ws-max".into()],
            volumes: Some(vec![volume(93)]),
            ..Fake::default()
        };
        let r = UsagePass::new(&fake, true).run().await;
        assert!(r.beat && r.errors.is_empty());
        assert_eq!(r.writes, 1);
        let r = UsagePass::new(&fake, true).run().await;
        assert_eq!((r.beat, r.writes), (true, 0));
        fake.volumes = Some(vec![volume(95)]);
        assert_eq!(UsagePass::new(&fake, true).run().await.writes, 1);
        let written = fake.written.lock().unwrap();
        assert_eq!(
            written["dev-ws-max"].as_ref().unwrap().volumes[0].percent,
            95
        );
    }

    /// A namespace that is no longer a workspace namespace loses it.
    #[tokio::test]
    async fn a_former_workspace_namespace_is_swept() {
        let fake = Fake {
            namespaces: vec![],
            volumes: Some(vec![]),
            ..Fake::default()
        };
        fake.written
            .lock()
            .unwrap()
            .insert("dev-ws-gone".into(), None);
        let r = UsagePass::new(&fake, true).run().await;
        assert_eq!(r.deletes, 1);
        assert!(fake.written.lock().unwrap().is_empty());
    }

    /// T9 (feature off): every `WorkspaceUsage` is swept, no source read,
    /// no beat.
    #[tokio::test]
    async fn off_every_usage_is_swept() {
        let fake = Fake {
            namespaces: vec!["dev-ws-max".into()],
            volumes: Some(vec![volume(93)]),
            ..Fake::default()
        };
        UsagePass::new(&fake, true).run().await;
        let r = UsagePass::new(&fake, false).run().await;
        assert_eq!((r.beat, r.writes, r.deletes), (false, 0, 1));
        assert!(fake.written.lock().unwrap().is_empty());
    }

    /// Longhorn unread: no beat, nothing written nor swept.
    #[tokio::test]
    async fn an_unread_source_keeps_what_is_written_and_does_not_beat() {
        let fake = Fake {
            namespaces: vec!["dev-ws-max".into()],
            volumes: None,
            ..Fake::default()
        };
        fake.written
            .lock()
            .unwrap()
            .insert("dev-ws-max".into(), None);
        let r = UsagePass::new(&fake, true).run().await;
        assert!(!r.beat);
        assert_eq!((r.writes, r.deletes, r.errors.len()), (0, 0, 1));
        assert_eq!(fake.written.lock().unwrap().len(), 1);
        assert_eq!(*fake.writes.lock().unwrap(), 0);
    }
}
