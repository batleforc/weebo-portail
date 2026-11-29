//! RFC 0009 phase 3 in the apiserver, with the operator's account: the
//! Longhorn volumes (`volumes.longhorn.io`, one namespace), the
//! `ResourceQuota`s, and the `WorkspaceUsage`s it writes. Nothing else is
//! written, and no right is granted: reading a `WorkspaceUsage` is bound by
//! weebo-si's `user-app` (decision V1, threat T9).

use std::collections::BTreeMap;

use catalog_api::{
    LABEL_MANAGED_BY, LABEL_WORKSPACE_NAMESPACE, MANAGED_BY, USAGE_NAME, WorkspaceUsage,
    WorkspaceUsageSpec, WorkspaceUsageStatus,
};
use catalog_application::PortError;
use catalog_application::usage::UsageStore;
use catalog_domain::usage::{QuotaView, VolumeView, quota, volume};
use k8s_openapi::api::core::v1::{Namespace, ResourceQuota};
use kube::api::{
    Api, ApiResource, DeleteParams, DynamicObject, GroupVersionKind, ListParams, ObjectMeta, Patch,
    PatchParams,
};
use kube::{Client, Resource, ResourceExt};

use crate::components::list_all;
use crate::{FIELD_MANAGER, port};

pub struct KubeUsage {
    client: Client,
    longhorn_namespace: String,
}

impl KubeUsage {
    pub fn new(client: Client, longhorn_namespace: String) -> Self {
        Self {
            client,
            longhorn_namespace,
        }
    }
}

impl UsageStore for KubeUsage {
    async fn workspace_namespaces(&self) -> Result<Vec<String>, PortError> {
        let api: Api<Namespace> = Api::all(self.client.clone());
        let selector = format!("{LABEL_WORKSPACE_NAMESPACE}=true");
        Ok(list_all(&api, ListParams::default().labels(&selector))
            .await?
            .iter()
            .map(ResourceExt::name_any)
            .collect())
    }

    async fn volumes(&self) -> Result<Vec<VolumeView>, PortError> {
        let ar = ApiResource::from_gvk(&GroupVersionKind::gvk("longhorn.io", "v1beta2", "Volume"));
        let api: Api<DynamicObject> =
            Api::namespaced_with(self.client.clone(), &self.longhorn_namespace, &ar);
        Ok(list_all(&api, ListParams::default())
            .await?
            .iter()
            .filter_map(|v| volume(&v.data))
            .collect())
    }

    async fn quotas(&self) -> Result<Vec<QuotaView>, PortError> {
        let api: Api<ResourceQuota> = Api::all(self.client.clone());
        Ok(list_all(&api, ListParams::default())
            .await?
            .iter()
            .flat_map(|q| {
                let ns = q.namespace().unwrap_or_default();
                let status = q.status.as_ref();
                let used = status.and_then(|s| s.used.as_ref());
                status
                    .and_then(|s| s.hard.as_ref())
                    .into_iter()
                    .flatten()
                    .filter_map(move |(resource, hard)| {
                        quota(&ns, resource, &used?.get(resource)?.0, &hard.0)
                    })
            })
            .collect())
    }

    async fn usages(&self) -> Result<BTreeMap<String, Option<WorkspaceUsageStatus>>, PortError> {
        let api: Api<WorkspaceUsage> = Api::all(self.client.clone());
        let selector = format!("{LABEL_MANAGED_BY}={MANAGED_BY}");
        Ok(list_all(&api, ListParams::default().labels(&selector))
            .await?
            .into_iter()
            .filter(|u| u.name_any() == USAGE_NAME)
            .map(|u| (u.namespace().unwrap_or_default(), u.status))
            .collect())
    }

    /// Server-side apply of the object, then of its status.
    async fn write(&self, namespace: &str, status: &WorkspaceUsageStatus) -> Result<(), PortError> {
        let api: Api<WorkspaceUsage> = Api::namespaced(self.client.clone(), namespace);
        let object = WorkspaceUsage {
            metadata: ObjectMeta {
                name: Some(USAGE_NAME.to_owned()),
                labels: Some(BTreeMap::from([(
                    LABEL_MANAGED_BY.to_owned(),
                    MANAGED_BY.to_owned(),
                )])),
                ..ObjectMeta::default()
            },
            spec: WorkspaceUsageSpec {},
            status: None,
        };
        let params = PatchParams::apply(FIELD_MANAGER).force();
        api.patch(USAGE_NAME, &params, &Patch::Apply(&object))
            .await
            .map_err(port)?;
        let body = serde_json::json!({
            "apiVersion": WorkspaceUsage::api_version(&()),
            "kind": WorkspaceUsage::kind(&()),
            "status": status,
        });
        api.patch_status(USAGE_NAME, &params, &Patch::Apply(&body))
            .await
            .map(drop)
            .map_err(port)
    }

    async fn delete(&self, namespace: &str) -> Result<(), PortError> {
        let api: Api<WorkspaceUsage> = Api::namespaced(self.client.clone(), namespace);
        match api.delete(USAGE_NAME, &DeleteParams::default()).await {
            Ok(_) => Ok(()),
            Err(kube::Error::Api(s)) if s.code == 404 => Ok(()),
            Err(e) => Err(port(e)),
        }
    }
}
