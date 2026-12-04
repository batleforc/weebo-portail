//! `task plugins:doc`: rewrites the generated parts of `docs/plugins.md`
//! and `docs/metriques.md` from the manifests of the registry.

use catalog_plugins::docs::{METRICS_MARK, PLUGINS_MARK, metrics_table, plugins_table, splice};
use catalog_plugins::{PLUGINS, manifests};

fn main() -> Result<(), String> {
    let all = manifests(PLUGINS).map_err(|e| e.to_string())?;
    for (file, mark, body) in [
        ("docs/plugins.md", PLUGINS_MARK, plugins_table(&all)),
        ("docs/metriques.md", METRICS_MARK, metrics_table(&all)),
    ] {
        let doc = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let new = splice(&doc, mark, &body)
            .ok_or(format!("{file}: no <!-- {mark}:start/end --> marks"))?;
        std::fs::write(file, new).map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(())
}
