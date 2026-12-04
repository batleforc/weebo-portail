//! The other bricks of a project (RFC 0007 phase 4): the CRs of
//! weebo-angos (`AngosRepository`), weebo-batlehub
//! (`BatleHubNamespaceClaim`) and weebo-authentik (`AuthentikApplication`)
//! become facets of the project their label names, and the `objects` check
//! of the Déploiement tab is drawn from them (RFC 0008 §4.2).
//!
//! A CR is untrusted input (any shape the apiserver holds, written by
//! whoever may write it): [`object`] keeps only what fits the bounds (cible
//! de fuzz `brick_object`), and the label ties only from a namespace allowed
//! to say so (threat T12).

use std::collections::BTreeMap;

use catalog_api::{Check, CheckValue, Facet, LABEL_COMPONENT, MAX_FACETS, Source};
use serde_json::Value;

/// Name of the check (RFC 0008 §4.2, « Les contrôles de départ »).
pub const OBJECTS_CHECK: &str = "objects";
/// The three states of a facet, from the kit `Ready` condition.
pub const READY: &str = "Ready";
pub const FAILED: &str = "Failed";
pub const UNKNOWN: &str = "Unknown";
/// Objects named in a check's message; the rest are counted.
const NAMED: usize = 8;
/// Longest `catalog.weebo.io/component` value kept: `<namespace>.<name>`.
const MAX_LABEL: usize = 63 + 1 + 253;

/// What the domain keeps of one CR of a brick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectView {
    pub source: Source,
    pub namespace: String,
    pub name: String,
    /// `catalog.weebo.io/component`, when it is there and bounded.
    pub component: Option<String>,
    /// `Ready`, `Failed` or `Unknown`.
    pub state: &'static str,
}

/// A lower-case DNS name of `max` characters at most.
pub(crate) fn dns(s: &str, max: usize) -> bool {
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    s.len() <= max
        && edge(s.chars().next())
        && edge(s.chars().last())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.'))
}

/// Most conditions looked at: the kit writes `Ready` first, then a handful
/// of advisories.
const MAX_CONDITIONS: usize = 32;

/// The kit `Ready` condition (`status.conditions[type=Ready].status`):
/// `True` is ready, `False` failed, anything else (absent, `Unknown`, a
/// stranger value) no answer, never ready.
fn state(v: &Value) -> &'static str {
    let ready = v
        .pointer("/status/conditions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_CONDITIONS)
        .find(|c| c.get("type").and_then(Value::as_str) == Some("Ready"))
        .and_then(|c| c.get("status"))
        .and_then(Value::as_str);
    match ready {
        Some("True") => READY,
        Some("False") => FAILED,
        _ => UNKNOWN,
    }
}

/// One CR of `source`, as the apiserver lists it. `None` when its name or
/// namespace is not a DNS name (nothing could name it). A label value that
/// is too long or not a string is dropped: the object then ties nothing.
pub fn object(source: Source, v: &Value) -> Option<ObjectView> {
    let meta = v.get("metadata")?;
    let name = meta.get("name")?.as_str()?;
    let namespace = meta.get("namespace")?.as_str()?;
    if !(dns(namespace, 63) && dns(name, 253)) {
        return None;
    }
    let component = meta
        .get("labels")
        .and_then(|l| l.get(LABEL_COMPONENT))
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty() && c.len() <= MAX_LABEL)
        .map(str::to_owned);
    Some(ObjectView {
        source,
        namespace: namespace.to_owned(),
        name: name.to_owned(),
        component,
        state: state(v),
    })
}

/// The objects of the project `namespace/name`, sorted by source then name,
/// 32 at most (threat T13). An object belongs to it **only** by the label
/// `catalog.weebo.io/component: <namespace>.<name>`, and only when its own
/// namespace may say so (`label_allowed`: the team's own, or one without
/// team; threat T12). These CRs carry no repository URL to match.
pub fn object_facets(
    namespace: &str,
    name: &str,
    objects: &[ObjectView],
    label_allowed: impl Fn(&str) -> bool,
) -> Vec<Facet> {
    let label = format!("{namespace}.{name}");
    // Two objects of one source and one name (two namespaces) stay apart.
    let mut found: BTreeMap<(Source, String), Facet> = BTreeMap::new();
    for o in objects
        .iter()
        .filter(|o| o.component.as_deref() == Some(label.as_str()) && label_allowed(&o.namespace))
    {
        let shown = if o.namespace == namespace {
            o.name.clone()
        } else {
            format!("{}/{}", o.namespace, o.name)
        };
        found.entry((o.source, shown.clone())).or_insert(Facet {
            source: o.source,
            // A Facet's name is at most 253 characters.
            name: shown.chars().take(253).collect(),
            sync: None,
            health: Some(o.state.to_owned()),
            link: None,
            revision: None,
            deployed_at: None,
            via: None,
            state: None,
            state_reason: None,
            tracked_ref: None,
            pinned: false,
            compare_url: None,
            deployed: None,
            newer_tags: Vec::new(),
            mixed: false,
        });
    }
    found.into_values().take(MAX_FACETS).collect()
}

/// One object: `Failed` is to do, `Unknown` to watch, `Ready` good.
pub(crate) fn value_of(f: &Facet) -> CheckValue {
    match f.health.as_deref() {
        Some(READY) => CheckValue::Ok,
        Some(FAILED) => CheckValue::Todo,
        _ => CheckValue::Watch,
    }
}

/// The `objects` check (RFC 0008 §4.2): « à faire » when an object of the
/// project is `Failed`, « à surveiller » when one is `Unknown`. Only the
/// facets of angos, BatleHub and Authentik count (Argo CD has its own
/// check). No object, no check.
pub fn objects_check(facets: &[Facet]) -> Option<Check> {
    let objects: Vec<&Facet> = facets
        .iter()
        .filter(|f| f.source != Source::Argocd)
        .collect();
    let worst = objects.iter().map(|f| value_of(f)).min()?;
    let reason = match worst {
        CheckValue::Todo => FAILED,
        CheckValue::Watch | CheckValue::Unknown => UNKNOWN,
        CheckValue::Ok => READY,
    };
    let at_worst: Vec<String> = objects
        .iter()
        .filter(|f| value_of(f) == worst)
        .map(|f| {
            format!(
                "{} {} is {}",
                f.source.as_str(),
                f.name,
                f.health.as_deref().unwrap_or(UNKNOWN)
            )
        })
        .collect();
    let mut message = at_worst
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if let Some(more) = at_worst.len().checked_sub(NAMED).filter(|n| *n > 0) {
        message.push_str(&format!(" (and {more} more)"));
    }
    Some(Check {
        name: OBJECTS_CHECK.to_owned(),
        value: worst,
        reason: reason.to_owned(),
        message: message.chars().take(1024).collect(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn cr(ns: &str, name: &str, label: Option<&str>, ready: Option<&str>) -> Value {
        let mut v = json!({ "metadata": { "name": name, "namespace": ns } });
        if let Some(l) = label {
            v["metadata"]["labels"] = json!({ LABEL_COMPONENT: l });
        }
        if let Some(r) = ready {
            v["status"] = json!({ "conditions": [
                { "type": "Ready", "status": r, "reason": "x", "message": "" }
            ]});
        }
        v
    }

    fn view(source: Source, ns: &str, name: &str, label: &str, ready: &str) -> ObjectView {
        object(source, &cr(ns, name, Some(label), Some(ready))).unwrap()
    }

    #[test]
    fn the_ready_condition_gives_the_state() {
        for (ready, state) in [
            (Some("True"), READY),
            (Some("False"), FAILED),
            (Some("Unknown"), UNKNOWN),
            (Some("yes"), UNKNOWN),
            (None, UNKNOWN),
        ] {
            let o = object(Source::Angos, &cr("angos", "ghcr", None, ready)).unwrap();
            assert_eq!(o.state, state, "{ready:?}");
            assert_eq!(o.component, None);
        }
    }

    /// Untrusted input: a name that is no DNS name gives nothing, a label
    /// past its bound ties nothing.
    #[test]
    fn an_object_is_bounded() {
        assert_eq!(object(Source::Angos, &json!({})), None);
        assert_eq!(object(Source::Angos, &cr("Angos", "x", None, None)), None);
        assert_eq!(object(Source::Angos, &cr("angos", "", None, None)), None);
        let long = "a".repeat(MAX_LABEL + 1);
        let o = object(Source::Angos, &cr("angos", "x", Some(&long), None)).unwrap();
        assert_eq!(o.component, None);
        let mut v = cr("angos", "x", None, None);
        v["metadata"]["labels"] = json!({ LABEL_COMPONENT: 3 });
        assert_eq!(object(Source::Angos, &v).unwrap().component, None);
    }

    /// Threat T12 (RFC 0007 §7.1): an object labelled from the namespace of
    /// another team is not tied; from the platform's or the team's own, it
    /// is.
    #[test]
    fn the_label_ties_only_from_an_allowed_namespace() {
        let objects = [
            view(
                Source::Angos,
                "angos",
                "weebodevimage",
                "team-weebo.weebodevimage",
                "True",
            ),
            view(
                Source::Batlehub,
                "team-weebo",
                "npm",
                "team-weebo.weebodevimage",
                "False",
            ),
            view(
                Source::Authentik,
                "team-mobile",
                "steal",
                "team-weebo.weebodevimage",
                "True",
            ),
            view(Source::Angos, "angos", "other", "team-weebo.other", "True"),
        ];
        let allowed = |ns: &str| ns == "angos" || ns == "team-weebo";
        let f = object_facets("team-weebo", "weebodevimage", &objects, allowed);
        let names: Vec<(Source, &str)> = f.iter().map(|f| (f.source, f.name.as_str())).collect();
        assert_eq!(
            names,
            [
                (Source::Angos, "angos/weebodevimage"),
                (Source::Batlehub, "npm")
            ]
        );
        assert_eq!(f[0].health.as_deref(), Some(READY));
        assert_eq!(f[1].health.as_deref(), Some(FAILED));
        assert!(object_facets("team-weebo", "weebodevimage", &objects, |_| false).is_empty());
    }

    /// RFC 0008 §4.2: `Failed` → to do, `Unknown` → to watch.
    #[test]
    fn the_check_is_the_worst_object() {
        let facet = |name: &str, health: &str| Facet {
            source: Source::Angos,
            name: name.into(),
            sync: None,
            health: Some(health.into()),
            link: None,
            revision: None,
            deployed_at: None,
            via: None,
            state: None,
            state_reason: None,
            tracked_ref: None,
            pinned: false,
            compare_url: None,
            deployed: None,
            newer_tags: Vec::new(),
            mixed: false,
        };
        let c = objects_check(&[facet("a", READY)]).unwrap();
        assert_eq!((c.value, c.reason.as_str()), (CheckValue::Ok, READY));
        let c = objects_check(&[facet("a", READY), facet("b", UNKNOWN)]).unwrap();
        assert_eq!((c.value, c.reason.as_str()), (CheckValue::Watch, UNKNOWN));
        let c = objects_check(&[facet("a", UNKNOWN), facet("b", FAILED)]).unwrap();
        assert_eq!((c.value, c.reason.as_str()), (CheckValue::Todo, FAILED));
        assert_eq!(c.message, "angos b is Failed");
        // Argo CD facets have their own check; none here: no check.
        let argo = Facet {
            source: Source::Argocd,
            ..facet("app", "Degraded")
        };
        assert_eq!(objects_check(&[argo]), None);
        assert_eq!(objects_check(&[]), None);
    }

    /// Threat T13: facets and message stay bounded.
    #[test]
    fn facets_and_message_are_bounded() {
        let objects: Vec<ObjectView> = (0..40)
            .map(|i| {
                view(
                    Source::Angos,
                    "angos",
                    &format!("r-{i:02}"),
                    "team-weebo.p",
                    "False",
                )
            })
            .collect();
        let f = object_facets("team-weebo", "p", &objects, |_| true);
        assert_eq!(f.len(), MAX_FACETS);
        let c = objects_check(&f).unwrap();
        assert!(c.message.ends_with("(and 24 more)"), "{}", c.message);
    }
}
