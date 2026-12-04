//! Writes the CRDs of `catalog-api` into every `--out <dir>` (`task recu`):
//! `deploy/crd/` and the chart's `crds/`.

use anyhow::{Context, bail};
use kube::CustomResourceExt;

/// schemars writes `minimum: 0.0` for unsigned integers; trivy's Kubernetes
/// parser wants an integer there and skips the whole file otherwise.
fn integral_bounds(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                if matches!(key.as_str(), "minimum" | "maximum")
                    && let Some(f) = v.as_f64()
                    && f.fract() == 0.0
                    && let Ok(i) = format!("{f}").parse::<i64>()
                {
                    *v = i.into();
                } else {
                    integral_bounds(v);
                }
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(integral_bounds),
        _ => {}
    }
}

fn render(mut value: serde_json::Value) -> anyhow::Result<String> {
    integral_bounds(&mut value);
    Ok(serde_json::to_string_pretty(&value)?)
}

/// `(file name, YAML)` of every CRD. JSON is valid YAML: no YAML encoder.
fn crds() -> anyhow::Result<Vec<(&'static str, String)>> {
    let resource = render(serde_json::to_value(catalog_api::Resource::crd())?)?;
    let component = render(serde_json::to_value(catalog_api::Component::crd())?)?;
    let build = render(serde_json::to_value(catalog_api::CatalogBuild::crd())?)?;
    let usage = render(serde_json::to_value(catalog_api::WorkspaceUsage::crd())?)?;
    let operations = render(serde_json::to_value(catalog_api::CatalogOperations::crd())?)?;
    let offer = render(serde_json::to_value(catalog_api::SelfServiceOffer::crd())?)?;
    let panel = render(serde_json::to_value(catalog_api::CatalogPanel::crd())?)?;
    Ok(vec![
        ("resource.yaml", format!("{resource}\n")),
        ("component.yaml", format!("{component}\n")),
        ("catalogbuild.yaml", format!("{build}\n")),
        ("workspaceusage.yaml", format!("{usage}\n")),
        ("catalogoperations.yaml", format!("{operations}\n")),
        ("selfserviceoffer.yaml", format!("{offer}\n")),
        ("catalogpanel.yaml", format!("{panel}\n")),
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
            assert!(
                !yaml.contains(": 0.0"),
                "{name}: float bound left for trivy"
            );
            for dir in ["crd", "charts/weebo-portail/crds"] {
                let committed = std::fs::read_to_string(format!("{root}/{dir}/{name}")).unwrap();
                assert_eq!(committed, yaml, "{dir}/{name} is stale: run `task recu`");
            }
        }
    }
}
