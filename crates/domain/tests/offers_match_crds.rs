//! RFC 0010 §4.3, « Refusé en CI »: every offer we ship (the chart's test
//! values, the example of docs/self-service.md) writes only paths of its
//! CRD's schema, with a compatible type, and covers the CRD's required
//! fields on the way. The CRDs are vendored copies under
//! `tests/fixtures/crds/`, each checked against its source (drift).
//! RFC 0012 §4.3, §14: every path we ship (the chart's test values) names
//! offers we ship, and sets only fields those offers have.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test: a panic is a failed test, with its message"
)]

use catalog_api::self_service::{FieldType, SelfServiceOfferSpec};
use catalog_domain::paths::{PathSpec, check_path};
use catalog_domain::self_service::check_offer;
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// `(vendored copy, its source in this repository)`. `ForgejoOrganization`
/// and `ForgejoRepository` come from weebo-forgejo: see
/// [`FROM_WEEBO_FORGEJO`].
const VENDORED: &[(&str, Option<&str>)] = &[
    (
        "crates/domain/tests/fixtures/crds/components.catalog.weebo.io.yaml",
        Some("deploy/crd/component.yaml"),
    ),
    (
        "crates/domain/tests/fixtures/crds/forgejoorganizations.forgejo.weebo.io.yaml",
        None,
    ),
    // weebo-forgejo's `deploy/crd/forgejorepository.yaml`, copied at
    // `dbb9be1` (v0.12.1), RFC 0011.
    (
        "crates/domain/tests/fixtures/crds/forgejorepositories.forgejo.weebo.io.yaml",
        None,
    ),
];

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap()
}

fn offers() -> Vec<SelfServiceOfferSpec> {
    let values: Value = serde_saphyr::from_str(&read(
        "deploy/charts/weebo-portail/tests/values-forges.yaml",
    ))
    .unwrap();
    serde_json::from_value(values["selfService"]["offers"].clone()).unwrap()
}

fn schema_of(o: &SelfServiceOfferSpec) -> Value {
    let name = o.kind.crd_name();
    let (path, _) = VENDORED
        .iter()
        .find(|(p, _)| p.ends_with(&format!("/{name}.yaml")))
        .unwrap_or_else(|| panic!("no vendored CRD {name} for offer {}", o.id));
    let crd: Value = serde_saphyr::from_str(&read(path)).unwrap();
    crd["spec"]["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == o.kind.version.as_str())
        .unwrap_or_else(|| panic!("{name} has no version {}", o.kind.version))["schema"]
        ["openAPIV3Schema"]
        .clone()
}

/// The schema of a field path, and the object schemas walked on the way
/// (with the key taken in each).
fn walk<'a>(root: &'a Value, path: &str) -> Option<(&'a Value, Vec<(&'a Value, String)>)> {
    let mut node = root;
    let mut seen = Vec::new();
    for part in path.split('.') {
        let (key, indexed) = match part.split_once('[') {
            Some((k, _)) => (k, true),
            None => (part, false),
        };
        seen.push((node, key.to_owned()));
        node = node.get("properties")?.get(key)?;
        if indexed {
            if node["type"] != "array" {
                return None;
            }
            seen.push((node, String::new()));
            node = node.get("items")?;
        }
    }
    Some((node, seen))
}

#[test]
fn vendored_crds_have_not_drifted() {
    for (copy, source) in VENDORED {
        let Some(source) = source else { continue };
        assert_eq!(
            read(copy),
            read(source),
            "{copy} is stale: copy {source} again"
        );
    }
}

/// `(vendored copy, its path in weebo-forgejo)`, refreshed by
/// `task crds:vendor` (identical to weebo-forgejo v0.12.1).
const FROM_WEEBO_FORGEJO: &[(&str, &str)] = &[
    (
        "crates/domain/tests/fixtures/crds/forgejoorganizations.forgejo.weebo.io.yaml",
        "deploy/crd/forgejoorganization.yaml",
    ),
    (
        "crates/domain/tests/fixtures/crds/forgejorepositories.forgejo.weebo.io.yaml",
        "deploy/crd/forgejorepository.yaml",
    ),
];

/// The copies match a checkout of weebo-forgejo when one is found
/// (`WEEBO_FORGEJO_DIR`, else `../weebo-si-operator/weebo-forgejo` beside
/// this repository). Without one, as in CI, there is nothing to compare:
/// it says so and passes.
#[test]
fn crds_vendored_from_weebo_forgejo_have_not_drifted() {
    let dir = std::env::var("WEEBO_FORGEJO_DIR")
        .unwrap_or_else(|_| format!("{ROOT}/../weebo-si-operator/weebo-forgejo"));
    if !std::path::Path::new(&dir).join("deploy/crd").is_dir() {
        eprintln!("no weebo-forgejo checkout at {dir}: drift not checked");
        return;
    }
    for (copy, source) in FROM_WEEBO_FORGEJO {
        let upstream = std::fs::read_to_string(format!("{dir}/{source}")).unwrap();
        assert!(
            read(copy) == upstream,
            "{copy} differs from weebo-forgejo's {source}: `task crds:vendor`, then check the offers"
        );
    }
}

#[test]
fn every_shipped_offer_matches_its_crd() {
    let offers = offers();
    assert!(
        !offers.is_empty(),
        "the test values ship the component offer"
    );
    for o in &offers {
        check_offer(o).unwrap();
        let schema = schema_of(o);
        for f in &o.fields {
            if f.path == "metadata.name" {
                continue;
            }
            let (node, _) = walk(&schema, &f.path)
                .unwrap_or_else(|| panic!("{}: {} is not in the CRD's schema", o.id, f.path));
            let ty = node["type"].as_str().unwrap_or_default();
            let int_or_string = node["x-kubernetes-int-or-string"] == true;
            let ok = match f.type_ {
                FieldType::Int => ty == "integer" || int_or_string,
                FieldType::Bool => ty == "boolean",
                _ => ty == "string" || int_or_string,
            };
            assert!(
                ok,
                "{}: {} is a {:?}, the CRD says {ty:?}",
                o.id, f.path, f.type_
            );
            if let (FieldType::Enum, Some(allowed)) = (f.type_, node["enum"].as_array()) {
                for v in &f.values {
                    assert!(
                        allowed.contains(&Value::from(v.as_str())),
                        "{}: {v} not in the CRD's enum",
                        o.id
                    );
                }
            }
        }
        // Required properties of every object the offer writes into.
        for f in o.fields.iter().filter(|f| f.path.starts_with("spec.")) {
            let (_, seen) = walk(&schema, &f.path).unwrap();
            let mut prefix = String::new();
            for (obj, key) in seen {
                for r in obj["required"].as_array().into_iter().flatten() {
                    let r = r.as_str().unwrap();
                    let want = if prefix.is_empty() {
                        r.to_owned()
                    } else {
                        format!("{prefix}.{r}")
                    };
                    let hit = want == "spec"
                        || o.fields.iter().any(|g| {
                            let p = g.path.replace("[0]", "");
                            p == want || p.starts_with(&format!("{want}."))
                        });
                    assert!(hit, "{}: the CRD requires {want}, no field gives it", o.id);
                }
                if !key.is_empty() {
                    prefix = if prefix.is_empty() {
                        key
                    } else {
                        format!("{prefix}.{key}")
                    };
                }
            }
        }
    }
}

/// The gate can fail: a path out of the schema, a wrong type, a required
/// field left out.
#[test]
fn the_gate_refuses_a_broken_offer() {
    let o = &offers()[0];
    let schema = schema_of(o);
    assert!(walk(&schema, "spec.nope").is_none());
    assert!(walk(&schema, "spec.visibility[0]").is_none(), "not a list");
    let (node, _) = walk(&schema, "spec.locations[0].slug").unwrap();
    assert_eq!(node["type"], "string");
    let (_, seen) = walk(&schema, "spec.locations[0].slug").unwrap();
    let required: Vec<&str> = seen
        .iter()
        .flat_map(|(n, _)| n["required"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    assert!(
        required.contains(&"locations") && required.contains(&"slug"),
        "{required:?}"
    );
}

/// The paths of the chart's test values (the one of values.yaml's comment).
fn paths() -> Vec<PathSpec> {
    let values: Value =
        serde_saphyr::from_str(&read("deploy/charts/weebo-portail/tests/values-paths.yaml"))
            .unwrap();
    serde_json::from_value(values["selfService"]["paths"].clone()).unwrap()
}

/// What a path sets that its offers do not have: an unknown offer, or a
/// value on a field path the offer does not declare (the render would
/// refuse it `invalid_field`, RFC 0012 §4.3).
fn misses(path: &PathSpec, offers: &[SelfServiceOfferSpec]) -> Vec<String> {
    let mut out = Vec::new();
    for step in &path.steps {
        let Some(offer) = offers.iter().find(|o| o.id == step.offer) else {
            out.push(format!("{}: no offer {}", path.id, step.offer));
            continue;
        };
        for key in step.values.keys() {
            if !offer.fields.iter().any(|f| f.path == *key) {
                out.push(format!("{}: {} has no field {key}", path.id, offer.id));
            }
        }
    }
    out
}

#[test]
fn every_shipped_path_matches_its_offers() {
    let (paths, offers) = (paths(), offers());
    assert!(!paths.is_empty(), "the test values ship nouveau-projet");
    for p in &paths {
        check_path(p).unwrap();
        assert_eq!(misses(p, &offers), Vec::<String>::new());
    }
    // The gate can fail: a field the offer lacks, an offer that is not shipped.
    let mut broken = paths[0].clone();
    broken.steps[0]
        .values
        .insert("spec.nope".into(), "{name}".into());
    broken.steps[1].offer = "nope".into();
    assert_eq!(misses(&broken, &offers).len(), 2);
}
