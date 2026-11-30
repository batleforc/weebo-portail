//! The chart as the cluster would receive it: `helm template` of
//! `deploy/charts/weebo-portail`, applied to envtest by the admin client.
//! Tests prove the chart's RBAC and admission policy, not a copy of them.

use std::path::Path;
use std::process::Command;

use kube::Client;
use kube::api::{Api, DynamicObject, Patch, PatchParams};
use kube::discovery::{Scope, pinned_kind};

/// The release namespace of every rendered chart in the tests.
pub const RELEASE_NAMESPACE: &str = "portal";

/// Kinds envtest serves (no Cilium, no apps controllers needed): what
/// [`apply_rbac`] applies.
const APPLIED: &[&str] = &[
    "Namespace",
    "ServiceAccount",
    "ConfigMap",
    "ClusterRole",
    "ClusterRoleBinding",
    "Role",
    "RoleBinding",
    "ValidatingAdmissionPolicy",
    "ValidatingAdmissionPolicyBinding",
];

#[derive(Debug, thiserror::Error)]
pub enum ChartError {
    #[error("running helm (task test runs it through mise): {0}")]
    Helm(#[from] std::io::Error),
    #[error("helm template failed: {0}")]
    Template(String),
    #[error("parsing the render: {0}")]
    Yaml(#[from] serde_saphyr::Error),
    #[error("a rendered document: {0}")]
    Json(#[from] serde_json::Error),
    #[error("applying to the apiserver: {0}")]
    Kube(#[from] kube::Error),
}

/// Every document of `helm template weebo-portail <chart> -n portal`, with
/// `--set` overrides (`key=value`).
pub fn render(sets: &[&str]) -> Result<Vec<DynamicObject>, ChartError> {
    render_with(&[], sets)
}

/// [`render`] with values files of the chart (`-f`), relative to its
/// directory (`tests/values-forges.yaml`).
pub fn render_with(files: &[&str], sets: &[&str]) -> Result<Vec<DynamicObject>, ChartError> {
    let chart = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/charts/weebo-portail");
    let mut cmd = Command::new("helm");
    cmd.args(["template", "weebo-portail"])
        .arg(&chart)
        .args(["--namespace", RELEASE_NAMESPACE]);
    for file in files {
        cmd.arg("-f").arg(chart.join(file));
    }
    for set in sets {
        cmd.args(["--set", set]);
    }
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(ChartError::Template(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let docs: Vec<serde_json::Value> = serde_saphyr::from_multiple(&text)?;
    docs.into_iter()
        .filter(|d| !d.is_null())
        .map(|d| Ok(serde_json::from_value(d)?))
        .collect()
}

/// Server-side applies, as admin, the rendered objects envtest can hold
/// (namespaces first). The workloads and the CiliumNetworkPolicies are left
/// out: envtest has no controller and no Cilium.
pub async fn apply_rbac(admin: &Client, docs: &[DynamicObject]) -> Result<(), ChartError> {
    let mut docs: Vec<&DynamicObject> = docs
        .iter()
        .filter(|d| {
            d.types
                .as_ref()
                .is_some_and(|t| APPLIED.contains(&t.kind.as_str()))
        })
        .collect();
    docs.sort_by_key(|d| d.types.as_ref().is_none_or(|t| t.kind != "Namespace"));
    for doc in docs {
        let Some(types) = &doc.types else { continue };
        let gvk = kube::api::GroupVersionKind::try_from(types)
            .map_err(|e| ChartError::Template(e.to_string()))?;
        let (ar, caps) = pinned_kind(admin, &gvk).await?;
        let api: Api<DynamicObject> = match (caps.scope, doc.metadata.namespace.as_deref()) {
            (Scope::Namespaced, Some(ns)) => {
                // A namespace the chart writes in without owning it (Argo
                // CD's, Longhorn's): there in a real cluster, laid here.
                let namespace = serde_json::json!({
                    "apiVersion": "v1", "kind": "Namespace", "metadata": { "name": ns }
                });
                Api::<k8s_openapi::api::core::v1::Namespace>::all(admin.clone())
                    .patch(
                        ns,
                        &PatchParams::apply("testkit"),
                        &Patch::Apply(&namespace),
                    )
                    .await?;
                Api::namespaced_with(admin.clone(), ns, &ar)
            }
            (Scope::Namespaced, None) => {
                Api::namespaced_with(admin.clone(), RELEASE_NAMESPACE, &ar)
            }
            (Scope::Cluster, _) => Api::all_with(admin.clone(), &ar),
        };
        let name = doc.metadata.name.clone().unwrap_or_default();
        api.patch(
            &name,
            &PatchParams::apply("testkit").force(),
            &Patch::Apply(doc),
        )
        .await?;
    }
    Ok(())
}
