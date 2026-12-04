//! RFC 0020 §6.9, §11: the parts of the docs generated from the manifests
//! (`task plugins:doc`, run by `task recu`), between two HTML comments, so
//! the list never forgets a plugin nor one of its metrics.

use crate::{Egress, Manifest, Side, TabOn};

/// `docs/plugins.md`, the list of the plugins of the repository.
pub const PLUGINS_MARK: &str = "plugins";
/// `docs/metriques.md`, the plugins' own metrics.
pub const METRICS_MARK: &str = "plugin-metrics";

fn code(items: impl IntoIterator<Item = String>) -> String {
    let all: Vec<String> = items.into_iter().map(|s| format!("`{s}`")).collect();
    if all.is_empty() {
        "—".into()
    } else {
        all.join(", ")
    }
}

/// One row per plugin: what it brings, what it needs.
pub fn plugins_table(manifests: &[Manifest]) -> String {
    let mut out = String::from(
        "| Plugin | Titre | Côté | Apporte | Droits | Egress | Secrets |\n| --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for m in manifests {
        let p = &m.provides;
        let mut brings = Vec::new();
        brings.extend(p.checks.iter().map(|c| format!("check `{c}`")));
        brings.extend(p.tabs.iter().map(|t| {
            let on = if t.on == TabOn::Component {
                "projet"
            } else {
                "brique"
            };
            format!("onglet `{}.{}` ({on})", m.id, t.id)
        }));
        brings.extend(p.pages.iter().map(|t| format!("page `{}`", t.id)));
        brings.extend(p.sources.iter().map(|s| format!("source `{}`", s.kind)));
        brings.extend(
            p.offers
                .iter()
                .map(|o| format!("règle d'offre `{}.{}` ({})", m.id, o.id, o.kind)),
        );
        if p.facets {
            brings.push("facettes".into());
        }
        let side = match m.side {
            Side::Operator => "opérateur",
            Side::Portal => "portail",
            Side::Both => "les deux",
        };
        let rights = code(
            m.needs
                .rbac
                .iter()
                .map(|r| format!("{} {}", r.verbs.join("/"), r.resources.join(","))),
        );
        let egress = code(m.needs.egress.iter().map(|e| match e {
            Egress::From { from } => from.clone(),
            Egress::Host { host, port } => format!("{host}:{port}"),
        }));
        out.push_str(&format!(
            "| `{}` | {} | {side} | {} | {rights} | {egress} | {} |\n",
            m.id,
            m.title,
            if brings.is_empty() {
                "—".into()
            } else {
                brings.join(", ")
            },
            code(m.needs.secrets.iter().cloned()),
        ));
    }
    out
}

/// The metrics the manifests declare (`weebo_plugin_<id>_*`).
pub fn metrics_table(manifests: &[Manifest]) -> String {
    let rows: Vec<String> = manifests
        .iter()
        .flat_map(|m| {
            m.metrics
                .iter()
                .map(move |n| format!("| `{n}` | `{}` |\n", m.id))
        })
        .collect();
    if rows.is_empty() {
        return "Aucun plugin du dépôt ne déclare de métrique propre.\n".into();
    }
    format!("| Métrique | Plugin |\n| --- | --- |\n{}", rows.concat())
}

/// `doc` with the part between `<!-- <mark>:start -->` and
/// `<!-- <mark>:end -->` replaced by `body`; `None` without the marks.
pub fn splice(doc: &str, mark: &str, body: &str) -> Option<String> {
    let start = format!("<!-- {mark}:start -->\n");
    let end = format!("<!-- {mark}:end -->");
    let (head, rest) = doc.split_once(&start)?;
    let (_, tail) = rest.split_once(&end)?;
    Some(format!("{head}{start}{body}{end}{tail}"))
}
