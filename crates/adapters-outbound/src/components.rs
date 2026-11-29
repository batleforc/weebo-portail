//! Phase 2 in the apiserver, with the operator's account: the `Component`s
//! and their status, the `WeeboSiUser`/`WeeboSiTeam` of the hardening, the
//! read rights of the team namespaces, the discovered projects of
//! `catalog-unclaimed`, and the `ForgejoRepository` mirrors. Phase 3: the
//! public copies of `catalog-public` and the finalizer of a declaration.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{
    Component, ComponentSpec, ComponentStatus, FINALIZER, LABEL_MANAGED_BY, LABEL_ORIGIN,
    LABEL_SOURCE, MANAGED_BY, ORIGIN_DISCOVERED, ORIGIN_PUBLISHED, SOURCE_FORGEJO_CR,
};
use catalog_application::PortError;
use catalog_application::components::{ComponentStore, ComponentView, MirrorSource, NamespaceView};
use catalog_domain::component::{
    MirrorView, NamespaceGrants, SHARE_PREFIX, TEAM_READERS, UserView,
};
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::api::rbac::v1::{PolicyRule, Role, RoleBinding, RoleRef, Subject};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::OwnerReference;
use kube::api::{
    Api, ApiResource, DeleteParams, DynamicObject, GroupVersionKind, ListParams, ObjectMeta, Patch,
    PatchParams,
};
use kube::{Client, Resource, ResourceExt};
use serde::de::DeserializeOwned;

use crate::{FIELD_MANAGER, port};

/// One page of a list.
const PAGE: u32 = 500;
/// The ClusterRole the team members are bound to (chart, `catalog.yaml`).
pub const CATALOG_READER: &str = "catalog-reader";

/// Every object of `api`, page by page.
async fn list_all<K>(api: &Api<K>, params: ListParams) -> Result<Vec<K>, PortError>
where
    K: Clone + DeserializeOwned + std::fmt::Debug,
{
    let mut out = Vec::new();
    let mut params = params.limit(PAGE);
    loop {
        let page = api.list(&params).await.map_err(port)?;
        out.extend(page.items);
        match page.metadata.continue_.filter(|c| !c.is_empty()) {
            Some(token) => params = params.continue_token(&token),
            None => return Ok(out),
        }
    }
}

fn hardening(client: &Client, kind: &str) -> Api<DynamicObject> {
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "hardening.weebo.io",
        "v1alpha1",
        kind,
    ));
    Api::all_with(client.clone(), &ar)
}

fn managed() -> BTreeMap<String, String> {
    BTreeMap::from([(LABEL_MANAGED_BY.to_owned(), MANAGED_BY.to_owned())])
}

pub struct KubeComponents {
    client: Client,
    public_namespace: String,
    unclaimed_namespace: String,
}

impl KubeComponents {
    pub fn new(client: Client, public_namespace: String, unclaimed_namespace: String) -> Self {
        Self {
            client,
            public_namespace,
            unclaimed_namespace,
        }
    }

    fn unclaimed(&self) -> Api<Component> {
        Api::namespaced(self.client.clone(), &self.unclaimed_namespace)
    }

    fn public(&self) -> Api<Component> {
        Api::namespaced(self.client.clone(), &self.public_namespace)
    }
}

fn view(c: Component) -> ComponentView {
    ComponentView {
        namespace: c.namespace().unwrap_or_default(),
        name: c.name_any(),
        uid: c.uid().unwrap_or_default(),
        labels: c.labels().clone(),
        deleting: c.metadata.deletion_timestamp.is_some(),
        finalized: c.finalizers().iter().any(|f| f == FINALIZER),
        spec: c.spec,
        status: c.status,
    }
}

async fn write_status(
    api: &Api<Component>,
    name: &str,
    status: &ComponentStatus,
) -> Result<(), PortError> {
    let body = serde_json::json!({
        "apiVersion": Component::api_version(&()),
        "kind": Component::kind(&()),
        "status": status,
    });
    api.patch_status(
        name,
        &PatchParams::apply(FIELD_MANAGER).force(),
        &Patch::Apply(&body),
    )
    .await
    .map(drop)
    .map_err(port)
}

fn user(o: &DynamicObject) -> UserView {
    let spec = o.data.get("spec");
    let text = |k: &str| {
        spec.and_then(|s| s.get(k))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    UserView {
        email: text("email"),
        team: text("team"),
        // The hardening's default is `active: true`.
        active: spec
            .and_then(|s| s.get("active"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true),
    }
}

fn subjects(names: &[String]) -> Vec<Subject> {
    names
        .iter()
        .map(|n| Subject {
            api_group: Some("rbac.authorization.k8s.io".into()),
            kind: "User".into(),
            name: n.clone(),
            namespace: None,
        })
        .collect()
}

fn binding(
    name: &str,
    kind: &str,
    role: &str,
    who: &[String],
    owner: Option<OwnerReference>,
) -> RoleBinding {
    RoleBinding {
        metadata: ObjectMeta {
            name: Some(name.to_owned()),
            labels: Some(managed()),
            owner_references: owner.map(|o| vec![o]),
            ..ObjectMeta::default()
        },
        role_ref: RoleRef {
            api_group: Some("rbac.authorization.k8s.io".into()),
            kind: kind.into(),
            name: role.into(),
        },
        subjects: Some(subjects(who)),
    }
}

fn owner_of(component: &str, uid: &str) -> OwnerReference {
    OwnerReference {
        api_version: Component::api_version(&()).into_owned(),
        kind: Component::kind(&()).into_owned(),
        name: component.to_owned(),
        uid: uid.to_owned(),
        controller: Some(true),
        block_owner_deletion: Some(false),
    }
}

async fn apply<K>(api: &Api<K>, name: &str, object: &K) -> Result<(), PortError>
where
    K: Clone + DeserializeOwned + serde::Serialize + std::fmt::Debug,
{
    api.patch(
        name,
        &PatchParams::apply(FIELD_MANAGER).force(),
        &Patch::Apply(object),
    )
    .await
    .map(drop)
    .map_err(port)
}

async fn delete<K>(api: &Api<K>, name: &str) -> Result<(), PortError>
where
    K: Clone + DeserializeOwned + std::fmt::Debug,
{
    match api.delete(name, &DeleteParams::default()).await {
        Ok(_) => Ok(()),
        Err(kube::Error::Api(s)) if s.code == 404 => Ok(()),
        Err(e) => Err(port(e)),
    }
}

impl ComponentStore for KubeComponents {
    async fn namespaces(&self) -> Result<Vec<NamespaceView>, PortError> {
        let api: Api<Namespace> = Api::all(self.client.clone());
        Ok(list_all(&api, ListParams::default())
            .await?
            .iter()
            .map(|n| NamespaceView {
                name: n.name_any(),
                labels: n.labels().clone(),
            })
            .collect())
    }

    async fn components(&self) -> Result<Vec<ComponentView>, PortError> {
        let api: Api<Component> = Api::all(self.client.clone());
        Ok(list_all(&api, ListParams::default())
            .await?
            .into_iter()
            .map(view)
            .collect())
    }

    /// Server-side apply of the whole status: what is absent is removed
    /// (a refused declaration empties its status).
    async fn write_status(
        &self,
        c: &ComponentView,
        status: &ComponentStatus,
    ) -> Result<(), PortError> {
        let api: Api<Component> = Api::namespaced(self.client.clone(), &c.namespace);
        write_status(&api, &c.name, status).await
    }

    async fn users(&self) -> Result<Vec<UserView>, PortError> {
        Ok(list_all(
            &hardening(&self.client, "WeeboSiUser"),
            ListParams::default(),
        )
        .await?
        .iter()
        .map(user)
        .collect())
    }

    async fn teams(&self) -> Result<BTreeSet<String>, PortError> {
        Ok(list_all(
            &hardening(&self.client, "WeeboSiTeam"),
            ListParams::default(),
        )
        .await?
        .iter()
        .map(ResourceExt::name_any)
        .collect())
    }

    async fn apply_grants(
        &self,
        namespace: &str,
        grants: &NamespaceGrants,
        owners: &BTreeMap<String, String>,
    ) -> Result<(), PortError> {
        let roles: Api<Role> = Api::namespaced(self.client.clone(), namespace);
        let bindings: Api<RoleBinding> = Api::namespaced(self.client.clone(), namespace);
        let mut wanted_roles = BTreeSet::new();
        let mut wanted_bindings = BTreeSet::new();
        if !grants.team_readers.is_empty() {
            let b = binding(
                TEAM_READERS,
                "ClusterRole",
                CATALOG_READER,
                &grants.team_readers,
                None,
            );
            apply(&bindings, TEAM_READERS, &b).await?;
            wanted_bindings.insert(TEAM_READERS.to_owned());
        }
        for share in &grants.shares {
            let Some(uid) = owners.get(&share.component) else {
                continue;
            };
            let name = format!("{SHARE_PREFIX}{}", share.component);
            let owner = owner_of(&share.component, uid);
            let role = Role {
                metadata: ObjectMeta {
                    name: Some(name.clone()),
                    labels: Some(managed()),
                    owner_references: Some(vec![owner.clone()]),
                    ..ObjectMeta::default()
                },
                rules: Some(vec![PolicyRule {
                    api_groups: Some(vec![catalog_api::GROUP.into()]),
                    resources: Some(vec!["components".into()]),
                    resource_names: Some(vec![share.component.clone()]),
                    verbs: vec!["get".into()],
                    non_resource_urls: None,
                }]),
            };
            apply(&roles, &name, &role).await?;
            apply(
                &bindings,
                &name,
                &binding(&name, "Role", &name, &share.subjects, Some(owner)),
            )
            .await?;
            wanted_roles.insert(name.clone());
            wanted_bindings.insert(name);
        }
        let selector = ListParams::default().labels(&format!("{LABEL_MANAGED_BY}={MANAGED_BY}"));
        for b in list_all(&bindings, selector.clone()).await? {
            let n = b.name_any();
            if !wanted_bindings.contains(&n) {
                delete(&bindings, &n).await?;
            }
        }
        for r in list_all(&roles, selector).await? {
            let n = r.name_any();
            if !wanted_roles.contains(&n) {
                delete(&roles, &n).await?;
            }
        }
        Ok(())
    }

    async fn discovered(&self) -> Result<Vec<String>, PortError> {
        let selector =
            format!("{LABEL_MANAGED_BY}={MANAGED_BY},{LABEL_ORIGIN}={ORIGIN_DISCOVERED}");
        Ok(
            list_all(&self.unclaimed(), ListParams::default().labels(&selector))
                .await?
                .iter()
                .map(ResourceExt::name_any)
                .collect(),
        )
    }

    async fn apply_discovered(&self, name: &str, spec: &ComponentSpec) -> Result<(), PortError> {
        let mut labels = managed();
        labels.insert(LABEL_ORIGIN.to_owned(), ORIGIN_DISCOVERED.to_owned());
        labels.insert(LABEL_SOURCE.to_owned(), SOURCE_FORGEJO_CR.to_owned());
        let object = Component {
            metadata: ObjectMeta {
                name: Some(name.to_owned()),
                labels: Some(labels),
                ..ObjectMeta::default()
            },
            spec: spec.clone(),
            status: None,
        };
        apply(&self.unclaimed(), name, &object).await
    }

    async fn delete_discovered(&self, name: &str) -> Result<(), PortError> {
        delete(&self.unclaimed(), name).await
    }

    async fn published(&self) -> Result<Vec<ComponentView>, PortError> {
        let selector = format!("{LABEL_MANAGED_BY}={MANAGED_BY},{LABEL_ORIGIN}={ORIGIN_PUBLISHED}");
        Ok(
            list_all(&self.public(), ListParams::default().labels(&selector))
                .await?
                .into_iter()
                .map(view)
                .collect(),
        )
    }

    async fn apply_published(
        &self,
        name: &str,
        source: &str,
        spec: &ComponentSpec,
        status: &ComponentStatus,
    ) -> Result<(), PortError> {
        let mut labels = managed();
        labels.insert(LABEL_ORIGIN.to_owned(), ORIGIN_PUBLISHED.to_owned());
        labels.insert(LABEL_SOURCE.to_owned(), source.to_owned());
        let object = Component {
            metadata: ObjectMeta {
                name: Some(name.to_owned()),
                labels: Some(labels),
                ..ObjectMeta::default()
            },
            spec: spec.clone(),
            status: None,
        };
        let api = self.public();
        apply(&api, name, &object).await?;
        write_status(&api, name, status).await
    }

    async fn delete_published(&self, name: &str) -> Result<(), PortError> {
        delete(&self.public(), name).await
    }

    /// Server-side apply of the finalizer alone, under its own field
    /// manager: `metadata.finalizers` is a set, the entries of Argo CD or
    /// of anyone else stay. Applying an empty list withdraws ours. The
    /// policy `catalog-operator-components` refuses this account any other
    /// change to a declaration (chart, `admission.yaml`).
    async fn set_finalizer(&self, c: &ComponentView, on: bool) -> Result<(), PortError> {
        let api: Api<Component> = Api::namespaced(self.client.clone(), &c.namespace);
        let finalizers: Vec<&str> = if on { vec![FINALIZER] } else { Vec::new() };
        let body = serde_json::json!({
            "apiVersion": Component::api_version(&()),
            "kind": Component::kind(&()),
            "metadata": { "name": c.name, "finalizers": finalizers },
        });
        match api
            .patch(
                &c.name,
                &PatchParams::apply(FINALIZER_MANAGER).force(),
                &Patch::Apply(&body),
            )
            .await
        {
            Ok(_) => Ok(()),
            // Already gone: nothing holds it any more.
            Err(kube::Error::Api(s)) if s.code == 404 => Ok(()),
            Err(e) => Err(port(e)),
        }
    }
}

/// Field manager of the finalizer, apart from the status's.
const FINALIZER_MANAGER: &str = "catalog-operator-finalizer";

/// `forgejorepositories.forgejo.weebo.io` in every namespace (the mirrors
/// are written by the admins today, RFC 0007 §4.2).
pub struct ForgejoMirrors {
    api: Api<DynamicObject>,
}

impl ForgejoMirrors {
    pub fn new(client: Client) -> Self {
        let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(
            "forgejo.weebo.io",
            "v1alpha1",
            "ForgejoRepository",
        ));
        Self {
            api: Api::all_with(client, &ar),
        }
    }
}

fn mirror(o: &DynamicObject) -> Option<MirrorView> {
    let spec = o.data.get("spec")?;
    let name = spec.get("name")?.as_str()?;
    let owner = ["organizationRef", "userRef"]
        .iter()
        .find_map(|k| spec.get(*k)?.get("name")?.as_str())?;
    Some(MirrorView {
        owner: owner.to_owned(),
        name: name.to_owned(),
        clone_addr: spec
            .get("migrate")
            .and_then(|m| m.get("cloneAddr"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    })
}

impl MirrorSource for ForgejoMirrors {
    async fn list(&self) -> Result<Vec<MirrorView>, PortError> {
        Ok(list_all(&self.api, ListParams::default())
            .await?
            .iter()
            .filter_map(mirror)
            .collect())
    }
}
