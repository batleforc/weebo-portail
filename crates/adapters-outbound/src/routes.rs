//! RFC 0008 phase 4: the `IngressRoute`s of Traefik
//! (`ingressroutes.traefik.io/v1alpha1`), read cluster-wide with the
//! operator's account (`get`, `list`, `watch` only, chart), the labelled
//! ones only: the label is the only way a route ties to a project (T12).

use catalog_api::LABEL_COMPONENT;
use catalog_application::PortError;
use catalog_application::components::RouteSource;
use catalog_domain::interfaces::{RouteView, route};
use kube::Client;
use kube::api::{Api, ApiResource, DynamicObject, GroupVersionKind, ListParams};

const PAGE: u32 = 500;
/// Most routes kept: past it the list is cut, not grown (RFC 0008 [R1]:
/// 11 on the cluster).
const MAX_ROUTES: usize = 5_000;

pub struct KubeRoutes {
    api: Api<DynamicObject>,
}

impl KubeRoutes {
    pub fn new(client: Client) -> Self {
        let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
            "traefik.io",
            "v1alpha1",
            "IngressRoute",
        ));
        Self {
            api: Api::all_with(client, &ar),
        }
    }
}

impl RouteSource for KubeRoutes {
    async fn list(&self) -> Result<Vec<RouteView>, PortError> {
        let mut views = Vec::new();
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
                route(&value)
            }));
            if views.len() >= MAX_ROUTES {
                // shortcut: cut without a word in the log (no tracing in this
                // crate), as the brick sources; warn if a cluster nears it.
                views.truncate(MAX_ROUTES);
                return Ok(views);
            }
            match page.metadata.continue_.filter(|c| !c.is_empty()) {
                Some(token) => params = params.continue_token(&token),
                None => return Ok(views),
            }
        }
    }
}
