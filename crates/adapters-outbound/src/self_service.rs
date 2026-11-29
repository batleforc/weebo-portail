//! RFC 0010 phase 1 in the apiserver, with the operator's account: the
//! team namespaces, the `AppProject`s of the Argo CD namespace (a Role
//! there), the offers' CRDs (`get` by name), the named `*NamespacePolicy`
//! kinds (`list`), and the `SelfServiceOffer`s it writes. Nothing else is
//! written, and no Secret is read (RFC 0010 §7.2).

use std::collections::BTreeMap;

use catalog_api::self_service::OfferKind;
use catalog_api::{
    LABEL_MANAGED_BY, LABEL_TEAM_NAMESPACE, LABEL_WORKSPACE_NAMESPACE, MANAGED_BY,
    SelfServiceOffer, SelfServiceOfferSpec, SelfServiceOfferStatus,
};
use catalog_application::PortError;
use catalog_application::self_service::{CrdView, OfferStore};
use catalog_domain::self_service::AppProjectView;
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
use kube::api::{
    Api, ApiResource, DeleteParams, DynamicObject, GroupVersionKind, ListParams, ObjectMeta, Patch,
    PatchParams,
};
use kube::{Client, Resource, ResourceExt};
use serde_json::Value;

use crate::components::list_all;
use crate::{FIELD_MANAGER, port};

pub struct KubeOffers {
    client: Client,
    argocd_namespace: String,
}

impl KubeOffers {
    pub fn new(client: Client, argocd_namespace: String) -> Self {
        Self {
            client,
            argocd_namespace,
        }
    }
}

/// Whole floats as integers (`minimum: 0.0` → `0`): k8s-openapi reads
/// them as `f64`, the apiserver hands the copied schema back as `0`, and
/// the status would otherwise differ at every pass (V4).
fn integral(v: &mut Value) {
    match v {
        Value::Number(n) => {
            if let Some(f) = n.as_f64().filter(|f| f.fract() == 0.0 && n.is_f64())
                && let Ok(i) = format!("{f}").parse::<i64>()
            {
                *v = Value::from(i);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(integral),
        Value::Object(m) => m.values_mut().for_each(integral),
        _ => {}
    }
}

fn not_found(e: &kube::Error) -> bool {
    matches!(e, kube::Error::Api(s) if s.code == 404)
}

impl OfferStore for KubeOffers {
    async fn teams(&self) -> Result<Vec<String>, PortError> {
        let api: Api<Namespace> = Api::all(self.client.clone());
        Ok(
            list_all(&api, ListParams::default().labels(LABEL_TEAM_NAMESPACE))
                .await?
                .iter()
                .filter(|n| !n.labels().contains_key(LABEL_WORKSPACE_NAMESPACE))
                .filter_map(|n| {
                    let team = n.labels().get(LABEL_TEAM_NAMESPACE)?;
                    (n.name_any() == format!("team-{team}")).then(|| team.clone())
                })
                .collect(),
        )
    }

    async fn app_projects(&self) -> Result<Vec<AppProjectView>, PortError> {
        let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
            "argoproj.io",
            "v1alpha1",
            "AppProject",
        ));
        let api: Api<DynamicObject> =
            Api::namespaced_with(self.client.clone(), &self.argocd_namespace, &ar);
        Ok(list_all(&api, ListParams::default())
            .await?
            .iter()
            .map(|p| AppProjectView::from_object(p.name_any(), &p.data))
            .collect())
    }

    async fn crd(&self, kind: &OfferKind) -> Result<Option<CrdView>, PortError> {
        let api: Api<CustomResourceDefinition> = Api::all(self.client.clone());
        let crd = match api.get(&kind.crd_name()).await {
            Ok(c) => c,
            Err(e) if not_found(&e) => return Ok(None),
            Err(e) => return Err(port(e)),
        };
        let generation = crd.metadata.generation.unwrap_or_default();
        Ok(crd
            .spec
            .versions
            .into_iter()
            .find(|v| v.name == kind.version)
            .and_then(|v| v.schema?.open_api_v3_schema)
            .and_then(|s| serde_json::to_value(s).ok())
            .map(|mut schema| {
                integral(&mut schema);
                schema
            })
            .map(|schema| CrdView {
                version_key: format!("{}/{generation}", kind.version),
                schema,
            }))
    }

    async fn policies(&self, kind: &OfferKind) -> Result<Option<Vec<Value>>, PortError> {
        let gvk = GroupVersionKind::gvk(&kind.group, &kind.version, &kind.kind);
        let ar = ApiResource::from_gvk_with_plural(&gvk, &kind.plural());
        let api: Api<DynamicObject> = Api::all_with(self.client.clone(), &ar);
        // shortcut: one page of 100 policies (one or two per operator
        // today); paginate if a cluster ever holds more.
        match api.list(&ListParams::default().limit(100)).await {
            Ok(list) => Ok(Some(list.items.into_iter().map(|p| p.data).collect())),
            // The policy's CRD is not installed: no policy (RFC 0010 §4.2).
            Err(e) if not_found(&e) => Ok(None),
            Err(e) => Err(port(e)),
        }
    }

    async fn offers(
        &self,
    ) -> Result<BTreeMap<String, (SelfServiceOfferSpec, Option<SelfServiceOfferStatus>)>, PortError>
    {
        let api: Api<SelfServiceOffer> = Api::all(self.client.clone());
        let selector = format!("{LABEL_MANAGED_BY}={MANAGED_BY}");
        Ok(list_all(&api, ListParams::default().labels(&selector))
            .await?
            .into_iter()
            .map(|o| (o.name_any(), (o.spec, o.status)))
            .collect())
    }

    /// Server-side apply of the object, then of its status.
    async fn write(
        &self,
        spec: &SelfServiceOfferSpec,
        status: &SelfServiceOfferStatus,
    ) -> Result<(), PortError> {
        let api: Api<SelfServiceOffer> = Api::all(self.client.clone());
        let object = SelfServiceOffer {
            metadata: ObjectMeta {
                name: Some(spec.id.clone()),
                labels: Some(BTreeMap::from([(
                    LABEL_MANAGED_BY.to_owned(),
                    MANAGED_BY.to_owned(),
                )])),
                ..ObjectMeta::default()
            },
            spec: spec.clone(),
            status: None,
        };
        let params = PatchParams::apply(FIELD_MANAGER).force();
        api.patch(&spec.id, &params, &Patch::Apply(&object))
            .await
            .map_err(port)?;
        let body = serde_json::json!({
            "apiVersion": SelfServiceOffer::api_version(&()),
            "kind": SelfServiceOffer::kind(&()),
            "status": status,
        });
        api.patch_status(&spec.id, &params, &Patch::Apply(&body))
            .await
            .map(drop)
            .map_err(port)
    }

    async fn delete(&self, name: &str) -> Result<(), PortError> {
        let api: Api<SelfServiceOffer> = Api::all(self.client.clone());
        match api.delete(name, &DeleteParams::default()).await {
            Ok(_) => Ok(()),
            Err(e) if not_found(&e) => Ok(()),
            Err(e) => Err(port(e)),
        }
    }
}
