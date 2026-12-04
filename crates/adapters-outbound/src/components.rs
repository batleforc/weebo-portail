//! Phase 2 in the apiserver, with the operator's account: the `Component`s
//! and their status, the `WeeboSiUser`/`WeeboSiTeam` of the hardening, the
//! read rights of the team namespaces, the discovered projects of
//! `catalog-unclaimed`, and the `ForgejoRepository` mirrors. Phase 3: the
//! public copies of `catalog-public` and the finalizer of a declaration.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{
    CatalogBuild, CatalogBuildSpec, CatalogOperations, CatalogOperationsSpec,
    CatalogOperationsStatus, CatalogPanel, CatalogPanelSpec, CatalogPanelStatus, Component,
    ComponentSpec, ComponentStatus, FINALIZER, LABEL_MANAGED_BY, LABEL_ORIGIN, LABEL_SOURCE,
    MANAGED_BY, ORIGIN_DISCOVERED, ORIGIN_PUBLISHED, Resource as Brick, ResourceStatus,
    SOURCE_FORGEJO_CR, tab_object_name,
};
use catalog_application::PortError;
use catalog_application::components::{
    BuildView, BuildWant, ComponentStore, ComponentView, MirrorSource, NamespaceView,
    OperationsWant, PanelWant,
};
use catalog_domain::component::{
    BUILD_SHARE_PREFIX, MirrorView, NamespaceGrants, OPERATIONS_SHARE_PREFIX, PANEL_SHARE_PREFIX,
    SHARE_PREFIX, Share, TEAM_BUILD_READERS, TEAM_OPERATIONS_READERS, TEAM_PANEL_READERS,
    TEAM_READERS, UserView,
};
use k8s_openapi::api::core::v1::Namespace;
use k8s_openapi::api::rbac::v1::{PolicyRule, Role, RoleBinding, RoleRef, Subject};
use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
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
/// The ClusterRole that reads `catalogbuilds` (chart, RFC 0008 §6.2).
pub const BUILD_READER: &str = "catalog-build-reader";
/// The ClusterRole that reads `catalogoperations` (chart, RFC 0008 §6.2).
pub const OPERATIONS_READER: &str = "catalog-operations-reader";
/// The ClusterRole that reads `catalogpanels` (chart, RFC 0020 §6.4).
pub const PANEL_READER: &str = "catalog-panel-reader";
/// On a `CatalogBuild`, a `CatalogOperations`: the feature that wrote it.
const SOURCE_BUILD: &str = "build";
const SOURCE_OPERATIONS: &str = "operations";

/// Every object of `api`, page by page.
pub(crate) async fn list_all<K>(api: &Api<K>, params: ListParams) -> Result<Vec<K>, PortError>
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

    /// Whether the installed CRD `crd` knows `status.<field>` (RFC 0014
    /// §6.3, RFC 0018 §6.2). Helm never upgrades `crds/`: an old one makes
    /// the apiserver drop the field without an error.
    pub async fn crd_knows(&self, crd: &str, field: &str) -> Result<bool, kube::Error> {
        self.crd_knows_in(crd, "status", field).await
    }

    /// [`Self::crd_knows`] for `<part>.<field>`: `spec.deployedFrom` of a
    /// `Resource` (RFC 0017 §4.3).
    pub async fn crd_knows_in(
        &self,
        crd: &str,
        part: &str,
        field: &str,
    ) -> Result<bool, kube::Error> {
        let api: Api<CustomResourceDefinition> = Api::all(self.client.clone());
        let crd = api.get(crd).await?;
        Ok(crd.spec.versions.iter().any(|v| {
            v.schema
                .as_ref()
                .and_then(|s| s.open_api_v3_schema.as_ref())
                .and_then(|s| s.properties.as_ref()?.get(part))
                .and_then(|s| s.properties.as_ref())
                .is_some_and(|p| p.contains_key(field))
        }))
    }
}

/// A Role reading one object of `resource` by name, owned by `owner`.
fn named_role(name: &str, resource: &str, object: &str, owner: &OwnerReference) -> Role {
    Role {
        metadata: ObjectMeta {
            name: Some(name.to_owned()),
            labels: Some(managed()),
            owner_references: Some(vec![owner.clone()]),
            ..ObjectMeta::default()
        },
        rules: Some(vec![PolicyRule {
            api_groups: Some(vec![catalog_api::GROUP.into()]),
            resources: Some(vec![resource.into()]),
            resource_names: Some(vec![object.to_owned()]),
            verbs: vec!["get".into()],
            non_resource_urls: None,
        }]),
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
        created: c.metadata.creation_timestamp.as_ref().map(|t| t.0),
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

/// The rights of one sensitive tab (RFC 0008 §6.2): its readers' binding
/// and its shares by name.
struct TabGrants<'a> {
    readers: &'a [String],
    shares: &'a [Share],
    binding: &'static str,
    reader: &'static str,
    prefix: &'static str,
    resource: &'static str,
}

/// Applies `role` unless the namespace already holds it: a pass that
/// changes no right writes nothing.
async fn put_role(w: &Wanted<'_>, name: &str, role: &Role) -> Result<(), PortError> {
    let same = w.have_roles.get(name).is_some_and(|h| {
        h.rules == role.rules && h.metadata.owner_references == role.metadata.owner_references
    });
    if same {
        return Ok(());
    }
    apply(w.roles, name, role).await
}

/// As [`put_role`], for a binding.
async fn put_binding(w: &Wanted<'_>, name: &str, b: &RoleBinding) -> Result<(), PortError> {
    let same = w.have_bindings.get(name).is_some_and(|h| {
        h.role_ref == b.role_ref
            && h.subjects == b.subjects
            && h.metadata.owner_references == b.metadata.owner_references
    });
    if same {
        return Ok(());
    }
    apply(w.bindings, name, b).await
}

/// What [`ComponentStore::apply_grants`] writes in one namespace.
struct Wanted<'a> {
    roles: &'a Api<Role>,
    bindings: &'a Api<RoleBinding>,
    /// What this operator already wrote there, by name.
    have_roles: &'a BTreeMap<String, Role>,
    have_bindings: &'a BTreeMap<String, RoleBinding>,
    owners: &'a BTreeMap<String, String>,
    wanted_roles: &'a mut BTreeSet<String>,
    wanted_bindings: &'a mut BTreeSet<String>,
}

async fn tab_grants(w: &mut Wanted<'_>, tab: &TabGrants<'_>) -> Result<(), PortError> {
    if !tab.readers.is_empty() {
        let b = binding(tab.binding, "ClusterRole", tab.reader, tab.readers, None);
        put_binding(w, tab.binding, &b).await?;
        w.wanted_bindings.insert(tab.binding.to_owned());
    }
    for share in tab.shares {
        let (Some(uid), Some(object)) = (
            w.owners.get(&share.component),
            tab_object_name(catalog_api::TargetKind::Component, &share.component),
        ) else {
            continue;
        };
        let name = format!("{}{}", tab.prefix, share.component);
        if name.len() > 253 {
            continue;
        }
        let owner = owner_of(&share.component, uid);
        put_role(w, &name, &named_role(&name, tab.resource, &object, &owner)).await?;
        put_binding(
            w,
            &name,
            &binding(&name, "Role", &name, &share.subjects, Some(owner)),
        )
        .await?;
        w.wanted_roles.insert(name.clone());
        w.wanted_bindings.insert(name);
    }
    Ok(())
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
                contact: catalog_domain::operations::contact_of(n.annotations()),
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
        let selector = ListParams::default().labels(&format!("{LABEL_MANAGED_BY}={MANAGED_BY}"));
        let have_bindings: BTreeMap<String, RoleBinding> = list_all(&bindings, selector.clone())
            .await?
            .into_iter()
            .map(|b| (b.name_any(), b))
            .collect();
        let have_roles: BTreeMap<String, Role> = list_all(&roles, selector)
            .await?
            .into_iter()
            .map(|r| (r.name_any(), r))
            .collect();
        let mut ctx = Wanted {
            roles: &roles,
            bindings: &bindings,
            have_roles: &have_roles,
            have_bindings: &have_bindings,
            owners,
            wanted_roles: &mut wanted_roles,
            wanted_bindings: &mut wanted_bindings,
        };
        if !grants.team_readers.is_empty() {
            let b = binding(
                TEAM_READERS,
                "ClusterRole",
                CATALOG_READER,
                &grants.team_readers,
                None,
            );
            put_binding(&ctx, TEAM_READERS, &b).await?;
            ctx.wanted_bindings.insert(TEAM_READERS.to_owned());
        }
        for share in &grants.shares {
            let Some(uid) = owners.get(&share.component) else {
                continue;
            };
            let name = format!("{SHARE_PREFIX}{}", share.component);
            let owner = owner_of(&share.component, uid);
            let role = named_role(&name, "components", &share.component, &owner);
            put_role(&ctx, &name, &role).await?;
            put_binding(
                &ctx,
                &name,
                &binding(&name, "Role", &name, &share.subjects, Some(owner)),
            )
            .await?;
            ctx.wanted_roles.insert(name.clone());
            ctx.wanted_bindings.insert(name);
        }
        for tab in [
            TabGrants {
                readers: &grants.build_readers,
                shares: &grants.build_shares,
                binding: TEAM_BUILD_READERS,
                reader: BUILD_READER,
                prefix: BUILD_SHARE_PREFIX,
                resource: "catalogbuilds",
            },
            TabGrants {
                readers: &grants.operations_readers,
                shares: &grants.operations_shares,
                binding: TEAM_OPERATIONS_READERS,
                reader: OPERATIONS_READER,
                prefix: OPERATIONS_SHARE_PREFIX,
                resource: "catalogoperations",
            },
        ] {
            tab_grants(&mut ctx, &tab).await?;
        }
        // RFC 0020 §6.4: the plugins' tabs, one binding for the team and a
        // named Role per shared panel.
        if !grants.panel_readers.is_empty() {
            let b = binding(
                TEAM_PANEL_READERS,
                "ClusterRole",
                PANEL_READER,
                &grants.panel_readers,
                None,
            );
            put_binding(&ctx, TEAM_PANEL_READERS, &b).await?;
            ctx.wanted_bindings.insert(TEAM_PANEL_READERS.to_owned());
        }
        for share in &grants.panel_shares {
            let Some(uid) = owners.get(&share.component) else {
                continue;
            };
            let name = format!("{PANEL_SHARE_PREFIX}{}-{}", share.key, share.component);
            if name.len() > 253 {
                continue;
            }
            let owner = owner_of(&share.component, uid);
            let role = named_role(&name, "catalogpanels", &share.panel, &owner);
            put_role(&ctx, &name, &role).await?;
            put_binding(
                &ctx,
                &name,
                &binding(&name, "Role", &name, &share.subjects, Some(owner)),
            )
            .await?;
            ctx.wanted_roles.insert(name.clone());
            ctx.wanted_bindings.insert(name);
        }
        for n in have_bindings
            .keys()
            .filter(|n| !wanted_bindings.contains(*n))
        {
            delete(&bindings, n).await?;
        }
        for n in have_roles.keys().filter(|n| !wanted_roles.contains(*n)) {
            delete(&roles, n).await?;
        }
        Ok(())
    }

    async fn builds(&self) -> Result<Vec<BuildView>, PortError> {
        let api: Api<CatalogBuild> = Api::all(self.client.clone());
        let selector = format!("{LABEL_MANAGED_BY}={MANAGED_BY}");
        Ok(list_all(&api, ListParams::default().labels(&selector))
            .await?
            .into_iter()
            .map(|b| BuildView {
                namespace: b.namespace().unwrap_or_default(),
                name: b.name_any(),
                status: b.status,
            })
            .collect())
    }

    /// Server-side apply of the object, then of its status. In its target's
    /// namespace it is owned by the `Component`; elsewhere (a brick, a
    /// public copy) the sweep removes it (RFC 0008 §4.2, correction V2).
    async fn apply_build(&self, b: &BuildWant) -> Result<(), PortError> {
        let api: Api<CatalogBuild> = Api::namespaced(self.client.clone(), &b.namespace);
        let mut labels = managed();
        labels.insert(LABEL_SOURCE.to_owned(), SOURCE_BUILD.to_owned());
        let object = CatalogBuild {
            metadata: ObjectMeta {
                name: Some(b.name.clone()),
                labels: Some(labels),
                owner_references: b
                    .owner
                    .as_ref()
                    .map(|(name, uid)| vec![owner_of(name, uid)]),
                ..ObjectMeta::default()
            },
            spec: CatalogBuildSpec {
                target: b.target.clone(),
            },
            status: None,
        };
        apply(&api, &b.name, &object).await?;
        let body = serde_json::json!({
            "apiVersion": CatalogBuild::api_version(&()),
            "kind": CatalogBuild::kind(&()),
            "status": b.status,
        });
        api.patch_status(
            &b.name,
            &PatchParams::apply(FIELD_MANAGER).force(),
            &Patch::Apply(&body),
        )
        .await
        .map(drop)
        .map_err(port)
    }

    async fn delete_build(&self, namespace: &str, name: &str) -> Result<(), PortError> {
        delete(
            &Api::<CatalogBuild>::namespaced(self.client.clone(), namespace),
            name,
        )
        .await
    }

    async fn resources(&self) -> Result<Vec<BuildView<ResourceStatus>>, PortError> {
        let mut out = Vec::new();
        for ns in [&self.public_namespace, &self.unclaimed_namespace] {
            let api: Api<Brick> = Api::namespaced(self.client.clone(), ns);
            out.extend(
                list_all(&api, ListParams::default())
                    .await?
                    .into_iter()
                    .map(|r| BuildView {
                        namespace: ns.clone(),
                        name: r.name_any(),
                        status: r.status,
                    }),
            );
        }
        Ok(out)
    }

    async fn write_resource_status(
        &self,
        namespace: &str,
        name: &str,
        status: &ResourceStatus,
    ) -> Result<(), PortError> {
        let api: Api<Brick> = Api::namespaced(self.client.clone(), namespace);
        let body = serde_json::json!({
            "apiVersion": Brick::api_version(&()),
            "kind": Brick::kind(&()),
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

    async fn operations(&self) -> Result<Vec<BuildView<CatalogOperationsStatus>>, PortError> {
        let api: Api<CatalogOperations> = Api::all(self.client.clone());
        let selector = format!("{LABEL_MANAGED_BY}={MANAGED_BY}");
        Ok(list_all(&api, ListParams::default().labels(&selector))
            .await?
            .into_iter()
            .map(|o| BuildView {
                namespace: o.namespace().unwrap_or_default(),
                name: o.name_any(),
                status: o.status,
            })
            .collect())
    }

    /// Like [`Self::apply_build`]: the object, then its status.
    async fn apply_operations(&self, o: &OperationsWant) -> Result<(), PortError> {
        let api: Api<CatalogOperations> = Api::namespaced(self.client.clone(), &o.namespace);
        let mut labels = managed();
        labels.insert(LABEL_SOURCE.to_owned(), SOURCE_OPERATIONS.to_owned());
        let object = CatalogOperations {
            metadata: ObjectMeta {
                name: Some(o.name.clone()),
                labels: Some(labels),
                owner_references: o
                    .owner
                    .as_ref()
                    .map(|(name, uid)| vec![owner_of(name, uid)]),
                ..ObjectMeta::default()
            },
            spec: CatalogOperationsSpec {
                target: o.target.clone(),
            },
            status: None,
        };
        apply(&api, &o.name, &object).await?;
        let body = serde_json::json!({
            "apiVersion": CatalogOperations::api_version(&()),
            "kind": CatalogOperations::kind(&()),
            "status": o.status,
        });
        api.patch_status(
            &o.name,
            &PatchParams::apply(FIELD_MANAGER).force(),
            &Patch::Apply(&body),
        )
        .await
        .map(drop)
        .map_err(port)
    }

    async fn delete_operations(&self, namespace: &str, name: &str) -> Result<(), PortError> {
        delete(
            &Api::<CatalogOperations>::namespaced(self.client.clone(), namespace),
            name,
        )
        .await
    }

    async fn panels(&self) -> Result<Vec<BuildView<CatalogPanelStatus>>, PortError> {
        let api: Api<CatalogPanel> = Api::all(self.client.clone());
        let selector = format!("{LABEL_MANAGED_BY}={MANAGED_BY}");
        Ok(list_all(&api, ListParams::default().labels(&selector))
            .await?
            .into_iter()
            .map(|p| BuildView {
                namespace: p.namespace().unwrap_or_default(),
                name: p.name_any(),
                status: p.status,
            })
            .collect())
    }

    /// Like [`Self::apply_operations`]: the object, owned by its
    /// `Component`, then its status.
    async fn apply_panel(&self, p: &PanelWant) -> Result<(), PortError> {
        use catalog_api::panel::{LABEL_PLUGIN, LABEL_TAB};
        let api: Api<CatalogPanel> = Api::namespaced(self.client.clone(), &p.namespace);
        let mut labels = managed();
        labels.insert(LABEL_PLUGIN.to_owned(), p.plugin.clone());
        labels.insert(LABEL_TAB.to_owned(), p.tab.clone());
        labels.insert(catalog_api::LABEL_COMPONENT.to_owned(), p.owner.0.clone());
        let object = CatalogPanel {
            metadata: ObjectMeta {
                name: Some(p.name.clone()),
                labels: Some(labels),
                owner_references: Some(vec![owner_of(&p.owner.0, &p.owner.1)]),
                ..ObjectMeta::default()
            },
            spec: CatalogPanelSpec {
                target: p.target.clone(),
                plugin: p.plugin.clone(),
                tab: p.tab.clone(),
            },
            status: None,
        };
        apply(&api, &p.name, &object).await?;
        let body = serde_json::json!({
            "apiVersion": CatalogPanel::api_version(&()),
            "kind": CatalogPanel::kind(&()),
            "status": p.status,
        });
        api.patch_status(
            &p.name,
            &PatchParams::apply(FIELD_MANAGER).force(),
            &Patch::Apply(&body),
        )
        .await
        .map(drop)
        .map_err(port)
    }

    async fn delete_panel(&self, namespace: &str, name: &str) -> Result<(), PortError> {
        delete(
            &Api::<CatalogPanel>::namespaced(self.client.clone(), namespace),
            name,
        )
        .await
    }

    async fn discovered(&self) -> Result<Vec<(String, ComponentSpec)>, PortError> {
        let selector =
            format!("{LABEL_MANAGED_BY}={MANAGED_BY},{LABEL_ORIGIN}={ORIGIN_DISCOVERED}");
        Ok(
            list_all(&self.unclaimed(), ListParams::default().labels(&selector))
                .await?
                .into_iter()
                .map(|c| (c.name_any(), c.spec))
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
