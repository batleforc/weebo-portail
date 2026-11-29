//! CRDs envtest has no operator for: Argo CD's `Application`, the
//! hardening's `WeeboSiUser`/`WeeboSiTeam`, weebo-forgejo's
//! `ForgejoRepository`; reduced copies of the DevWorkspace Operator's
//! `DevWorkspace`, Longhorn's `Volume` and Traefik's `IngressRoute`. Schemaless (`x-kubernetes-preserve-unknown-fields`):
//! the tests write what those operators' objects hold.

use std::time::Duration;

use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
use kube::Client;
use kube::api::{Api, ApiResource, DynamicObject, GroupVersionKind, ListParams, PostParams};

#[derive(Debug, thiserror::Error)]
pub enum CrdError {
    #[error("installing a CRD: {0}")]
    Kube(#[from] kube::Error),
    #[error("a CRD manifest: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0} never became served")]
    NotServed(String),
    #[error("a CRD fixture: {0}")]
    Yaml(#[from] serde_saphyr::Error),
}

/// Installs one schemaless CRD and waits until it is served.
pub async fn install(
    admin: &Client,
    group: &str,
    kind: &str,
    plural: &str,
    namespaced: bool,
) -> Result<(), CrdError> {
    let crd: CustomResourceDefinition = serde_json::from_value(serde_json::json!({
        "apiVersion": "apiextensions.k8s.io/v1",
        "kind": "CustomResourceDefinition",
        "metadata": { "name": format!("{plural}.{group}") },
        "spec": {
            "group": group,
            "names": { "kind": kind, "plural": plural, "singular": kind.to_lowercase() },
            "scope": if namespaced { "Namespaced" } else { "Cluster" },
            "versions": [{
                "name": "v1alpha1", "served": true, "storage": true,
                "schema": { "openAPIV3Schema": { "type": "object", "x-kubernetes-preserve-unknown-fields": true } }
            }]
        }
    }))?;
    serve(admin, &crd, group, "v1alpha1", kind).await
}

/// Creates `crd` and waits until `group/version` `kind` is served.
async fn serve(
    admin: &Client,
    crd: &CustomResourceDefinition,
    group: &str,
    version: &str,
    kind: &str,
) -> Result<(), CrdError> {
    Api::<CustomResourceDefinition>::all(admin.clone())
        .create(&PostParams::default(), crd)
        .await?;
    let ar = ApiResource::from_gvk(&GroupVersionKind::gvk(group, version, kind));
    let api: Api<DynamicObject> = Api::all_with(admin.clone(), &ar);
    for _ in 0..100 {
        if api.list(&ListParams::default()).await.is_ok() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(CrdError::NotServed(kind.to_owned()))
}

/// The DevWorkspace Operator's `DevWorkspace` (`workspace.devfile.io/v1alpha2`),
/// from the reduced copy in `fixtures/crd/` (typed status, status subresource).
pub async fn install_devworkspace(admin: &Client) -> Result<(), CrdError> {
    let crd: CustomResourceDefinition = serde_saphyr::from_str(include_str!(
        "../fixtures/crd/devworkspaces.workspace.devfile.io.yaml"
    ))?;
    serve(
        admin,
        &crd,
        "workspace.devfile.io",
        "v1alpha2",
        "DevWorkspace",
    )
    .await
}

/// Longhorn's `Volume` (`longhorn.io/v1beta2`), from the reduced copy in
/// `fixtures/crd/` (typed size fields, status subresource).
pub async fn install_longhorn(admin: &Client) -> Result<(), CrdError> {
    let crd: CustomResourceDefinition =
        serde_saphyr::from_str(include_str!("../fixtures/crd/volumes.longhorn.io.yaml"))?;
    serve(admin, &crd, "longhorn.io", "v1beta2", "Volume").await
}

/// RFC 0007 phase 4: weebo-angos's `AngosRepository`, weebo-batlehub's
/// `BatleHubNamespaceClaim` and weebo-authentik's `AuthentikApplication`
/// (`v1alpha1`), from the reduced copies in `fixtures/crd/` (kit
/// `status.conditions` typed, status subresource).
pub async fn install_bricks(admin: &Client) -> Result<(), CrdError> {
    for (text, group, kind) in [
        (
            include_str!("../fixtures/crd/angosrepositories.angos.weebo.io.yaml"),
            "angos.weebo.io",
            "AngosRepository",
        ),
        (
            include_str!("../fixtures/crd/batlehubnamespaceclaims.batlehub.weebo.io.yaml"),
            "batlehub.weebo.io",
            "BatleHubNamespaceClaim",
        ),
        (
            include_str!("../fixtures/crd/authentikapplications.authentik.weebo.io.yaml"),
            "authentik.weebo.io",
            "AuthentikApplication",
        ),
    ] {
        let crd: CustomResourceDefinition = serde_saphyr::from_str(text)?;
        serve(admin, &crd, group, "v1alpha1", kind).await?;
    }
    Ok(())
}

/// RFC 0008 phase 4: Traefik's `IngressRoute` (`traefik.io/v1alpha1`),
/// from the reduced copy in `fixtures/crd/` (`spec.routes[].match` typed).
pub async fn install_ingressroute(admin: &Client) -> Result<(), CrdError> {
    let crd: CustomResourceDefinition = serde_saphyr::from_str(include_str!(
        "../fixtures/crd/ingressroutes.traefik.io.yaml"
    ))?;
    serve(admin, &crd, "traefik.io", "v1alpha1", "IngressRoute").await
}

/// `WeeboSiUser`, `WeeboSiTeam` (cluster-wide) and `ForgejoRepository`.
pub async fn install_phase2(admin: &Client) -> Result<(), CrdError> {
    install(
        admin,
        "hardening.weebo.io",
        "WeeboSiUser",
        "weebosiusers",
        false,
    )
    .await?;
    install(
        admin,
        "hardening.weebo.io",
        "WeeboSiTeam",
        "weebositeams",
        false,
    )
    .await?;
    install(
        admin,
        "forgejo.weebo.io",
        "ForgejoRepository",
        "forgejorepositories",
        true,
    )
    .await
}

/// Creates (as admin) one object of a CRD installed above.
pub async fn create(admin: &Client, object: serde_json::Value) -> Result<(), CrdError> {
    let o: DynamicObject = serde_json::from_value(object)?;
    let types = o.types.clone().unwrap_or_default();
    let gvk = GroupVersionKind::try_from(&types).map_err(|e| CrdError::NotServed(e.to_string()))?;
    let ar = ApiResource::from_gvk(&gvk);
    let api: Api<DynamicObject> = match o.metadata.namespace.as_deref() {
        Some(ns) => Api::namespaced_with(admin.clone(), ns, &ar),
        None => Api::all_with(admin.clone(), &ar),
    };
    api.create(&PostParams::default(), &o).await?;
    Ok(())
}
