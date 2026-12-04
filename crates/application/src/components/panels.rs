//! RFC 0020 §6.4: writing the plugins' `CatalogPanel`s.

use catalog_api::CatalogPanelStatus;

use super::{BuildView, ComponentPass, ComponentReport, ComponentStore, PanelWant};

impl<S: ComponentStore, F, M, E> ComponentPass<S, F, M, E> {
    /// Writes the wanted panels whose status changed, and deletes every
    /// other one this operator wrote (a plugin off or unknown, a tab gone),
    /// but those of a plugin that gave no answer (`kept`: namespace and name
    /// prefix). A failed listing writes and deletes nothing.
    pub(super) async fn sweep_panels(
        &self,
        wanted: &[PanelWant],
        kept: &[(String, String)],
        existing: Option<&[BuildView<CatalogPanelStatus>]>,
        report: &mut ComponentReport,
    ) {
        let Some(existing) = existing else {
            return;
        };
        for w in wanted {
            let same = existing.iter().any(|e| {
                e.namespace == w.namespace
                    && e.name == w.name
                    && e.status.as_ref() == Some(&w.status)
            });
            if !same && let Err(e) = self.store.apply_panel(w).await {
                report
                    .errors
                    .push(format!("catalog panel {}/{}: {e}", w.namespace, w.name));
            }
        }
        for e in existing {
            let want = wanted
                .iter()
                .any(|w| w.namespace == e.namespace && w.name == e.name);
            let keep = kept
                .iter()
                .any(|(ns, prefix)| *ns == e.namespace && e.name.starts_with(prefix.as_str()));
            if !want
                && !keep
                && let Err(err) = self.store.delete_panel(&e.namespace, &e.name).await
            {
                report.errors.push(format!(
                    "sweeping catalog panel {}/{}: {err}",
                    e.namespace, e.name
                ));
            }
        }
    }
}
