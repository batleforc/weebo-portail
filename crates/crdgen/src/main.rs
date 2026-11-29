//! Writes the CRDs of `catalog-api` into every `--out <dir>` (`task recu`):
//! `deploy/crd/` and the chart's `crds/`.

use anyhow::{Context, bail};
use kube::CustomResourceExt;

/// `(file name, YAML)` of every CRD. JSON is valid YAML: no YAML encoder.
fn crds() -> anyhow::Result<Vec<(&'static str, String)>> {
    let resource = serde_json::to_string_pretty(&catalog_api::Resource::crd())?;
    let component = serde_json::to_string_pretty(&catalog_api::Component::crd())?;
    let build = serde_json::to_string_pretty(&catalog_api::CatalogBuild::crd())?;
    let usage = serde_json::to_string_pretty(&catalog_api::WorkspaceUsage::crd())?;
    let operations = serde_json::to_string_pretty(&catalog_api::CatalogOperations::crd())?;
    Ok(vec![
        ("resource.yaml", format!("{resource}\n")),
        ("component.yaml", format!("{component}\n")),
        ("catalogbuild.yaml", format!("{build}\n")),
        ("workspaceusage.yaml", format!("{usage}\n")),
        ("catalogoperations.yaml", format!("{operations}\n")),
    ])
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut outs = Vec::new();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--out", Some(dir)) => outs.push(dir),
            _ => bail!("usage: crdgen --out <dir> [--out <dir>...]"),
        }
    }
    if outs.is_empty() {
        bail!("usage: crdgen --out <dir> [--out <dir>...]");
    }
    let crds = crds()?;
    for out in &outs {
        std::fs::create_dir_all(out).with_context(|| format!("creating {out}"))?;
        for (name, yaml) in &crds {
            let path = format!("{out}/{name}");
            std::fs::write(&path, yaml).with_context(|| format!("writing {path}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The committed CRDs are the ones the code produces (`task recu`).
    #[test]
    fn committed_crds_match_the_code() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy");
        for (name, yaml) in super::crds().unwrap() {
            for dir in ["crd", "charts/weebo-portail/crds"] {
                let committed = std::fs::read_to_string(format!("{root}/{dir}/{name}")).unwrap();
                assert_eq!(committed, yaml, "{dir}/{name} is stale: run `task recu`");
            }
        }
    }
}
