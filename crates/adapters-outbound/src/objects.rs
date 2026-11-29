//! RFC 0007 phase 4: the CRs of the other bricks, read cluster-wide with
//! the operator's account (`get`, `list`, `watch` only, chart):
//! `angosrepositories.angos.weebo.io`, `batlehubnamespaceclaims.batlehub.weebo.io`,
//! `authentikapplications.authentik.weebo.io`, all `v1alpha1`.

use catalog_api::{LABEL_COMPONENT, Source};
use catalog_application::PortError;
use catalog_application::components::ObjectSource;
use catalog_domain::objects::{ObjectView, object};
use kube::Client;
use kube::api::{Api, ApiResource, DynamicObject, GroupVersionKind, ListParams};

/// One page of a list (RFC 0007 [R2]: 8, 4 and 13 objects on the cluster).
const PAGE: u32 = 500;
/// Most objects kept of one source: past it the list is cut, not grown.
const MAX_OBJECTS: usize = 5_000;

/// The group, kind of the CR that `source` reads; `None` for Argo CD,
/// which is read by `ArgoApplications`.
pub const fn kind_of(source: Source) -> Option<(&'static str, &'static str)> {
    match source {
        Source::Angos => Some(("angos.weebo.io", "AngosRepository")),
        Source::Batlehub => Some(("batlehub.weebo.io", "BatleHubNamespaceClaim")),
        Source::Authentik => Some(("authentik.weebo.io", "AuthentikApplication")),
        Source::Argocd => None,
    }
}

/// The CRs of one brick, in every namespace.
pub struct KubeObjects {
    source: Source,
    api: Api<DynamicObject>,
}

impl KubeObjects {
    /// `None` for a source that is no CR brick (`argocd`).
    pub fn new(client: Client, source: Source) -> Option<Self> {
        let (group, kind) = kind_of(source)?;
        let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(group, "v1alpha1", kind));
        Some(Self {
            source,
            api: Api::all_with(client, &ar),
        })
    }
}

impl ObjectSource for KubeObjects {
    fn source(&self) -> Source {
        self.source
    }

    async fn list(&self) -> Result<Vec<ObjectView>, PortError> {
        let mut views = Vec::new();
        // Only what carries the label can be tied: the rest stays on the
        // apiserver (and never fills the cap).
        let mut params = ListParams::default().labels(LABEL_COMPONENT).limit(PAGE);
        loop {
            let page = self
                .api
                .list(&params)
                .await
                .map_err(|e| PortError(e.to_string()))?;
            views.extend(page.items.iter().filter_map(|o| {
                // The domain reads the JSON the apiserver holds (fuzzed).
                let value = serde_json::to_value(o).ok()?;
                object(self.source, &value)
            }));
            if views.len() >= MAX_OBJECTS {
                // shortcut: cut without a word in the log (no tracing in this
                // crate); worth a warning if a cluster ever nears the cap.
                views.truncate(MAX_OBJECTS);
                return Ok(views);
            }
            match page.metadata.continue_.filter(|c| !c.is_empty()) {
                Some(token) => params = params.continue_token(&token),
                None => return Ok(views),
            }
        }
    }
}
