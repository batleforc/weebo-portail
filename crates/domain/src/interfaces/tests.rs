use serde_json::json;

use super::*;
use crate::descriptor;

/// T4: whatever leaves the repository, or is encoded to, is refused before
/// any forge is asked. A leading `./` is dropped, nothing else is changed.
#[test]
fn a_path_never_leaves_the_repository() {
    for (bad, why) in [
        ("", PathError::Empty),
        ("../secret", PathError::Parent),
        ("../../autre-depot/secret", PathError::Parent),
        ("docs/../../x", PathError::Parent),
        ("docs/..", PathError::Parent),
        ("/etc/passwd", PathError::Absolute),
        ("\\\\host\\share", PathError::Absolute),
        ("C:/x", PathError::Scheme),
        ("file:docs/x", PathError::Scheme),
        ("docs/%2e%2e/x", PathError::Encoded),
        ("%2e%2e/x", PathError::Encoded),
        ("docs//x", PathError::Character),
        ("docs/./x", PathError::Character),
        (".", PathError::Character),
        ("docs/", PathError::Character),
        ("docs\\..\\x", PathError::Character),
        ("docs/x y", PathError::Character),
        ("docs/x?y", PathError::Character),
        ("docs/x#y", PathError::Character),
        ("docs/\u{0}x", PathError::Character),
        ("docs/é", PathError::Character),
        ("~/x", PathError::Character),
        ("././x", PathError::Character),
    ] {
        assert_eq!(RepoPath::parse(bad), Err(why), "{bad:?}");
    }
    assert_eq!(RepoPath::parse(&"a".repeat(201)), Err(PathError::TooLong));
    assert!(RepoPath::parse(&"a".repeat(200)).is_ok());
    for (ok, kept) in [
        ("./docs/openapi.json", "docs/openapi.json"),
        ("docs/openapi.yaml", "docs/openapi.yaml"),
        (".well-known/api_v1.json", ".well-known/api_v1.json"),
        ("openapi.json", "openapi.json"),
    ] {
        assert_eq!(RepoPath::parse(ok).unwrap().as_str(), kept);
    }
}

/// T4, §6.P.9: a URL is never a path; an `https://` one is a link, the
/// rest is no link at all.
#[test]
fn a_url_is_a_link_never_a_path() {
    assert_eq!(
        classify("https://169.254.169.254/latest/meta-data"),
        Definition::Url(Some("https://169.254.169.254/latest/meta-data".into()))
    );
    for no_link in [
        "http://169.254.169.254/latest/meta-data",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "//evil.example/x",
        "HTTPS://x",
    ] {
        assert_eq!(classify(no_link), Definition::Url(None), "{no_link}");
    }
    assert_eq!(
        classify("../../autre-depot/secret"),
        Definition::Refused(PathError::Parent)
    );
    assert!(matches!(
        classify(" ./docs/openapi.json "),
        Definition::Relative(_)
    ));
}

fn api_doc(definition: serde_json::Value) -> serde_json::Value {
    json!({ "kind": "API", "metadata": { "name": "app-a-api" },
            "spec": { "type": "openapi", "lifecycle": "production", "owner": "a",
                      "definition": definition } })
}

/// RFC 0008 §4.2: type, lifecycle and owner are required; a definition
/// is a text or `{$text}` and nothing else.
#[test]
fn an_api_document_is_read_strictly() {
    let a = api(&api_doc(json!({ "$text": "./docs/openapi.json" }))).unwrap();
    assert_eq!(
        (a.name.as_str(), a.type_.as_str(), a.owner.as_str()),
        ("app-a-api", "openapi", "a")
    );
    assert!(matches!(a.definition, Definition::Relative(_)));
    assert!(matches!(
        api(&api_doc(json!("openapi: 3.1.0"))).unwrap().definition,
        Definition::Inline(_)
    ));
    for bad in [
        json!({ "$text": "x", "$yaml": "y" }),
        json!({ "$json": "x" }),
        json!({ "$text": 1 }),
        json!(42),
        json!(null),
    ] {
        assert_eq!(api(&api_doc(bad)), Err("spec.definition"));
    }
    let mut doc = api_doc(json!("x"));
    doc["spec"]["owner"] = json!("");
    assert_eq!(api(&doc), Err("spec.owner"));
    doc["metadata"]["name"] = json!("<script>");
    assert_eq!(api(&doc), Err("metadata.name"));
}

const OPENAPI: &str = "openapi: 3.1.0\ninfo:\n  title: app-a\n  version: '1'\npaths:\n  /x: {}\n";

/// RFC 0008 §4.2: readable means `openapi`, `info.title` and `paths`, in
/// YAML or JSON of 1 MiB at most.
#[test]
fn readable_means_its_required_keys() {
    assert_eq!(
        spec_state("openapi", OPENAPI.as_bytes()),
        SpecState::Readable
    );
    let json = r#"{"openapi":"3.0.3","info":{"title":"a","version":"1"},"paths":{}}"#;
    assert_eq!(spec_state("openapi", json.as_bytes()), SpecState::Readable);
    for bad in [
        "info:\n  title: a\npaths: {}\n",
        "openapi: 3.1.0\npaths: {}\n",
        "openapi: 3.1.0\ninfo:\n  title: ''\npaths: {}\n",
        "openapi: 3.1.0\ninfo:\n  title: a\n",
        "openapi: 3.1.0\ninfo: [x]\npaths: {}\n",
        "not: [yaml",
        "",
    ] {
        assert_eq!(
            spec_state("openapi", bad.as_bytes()),
            SpecState::Unreadable,
            "{bad}"
        );
    }
    assert_eq!(spec_state("openapi", &[0xff, 0xfe]), SpecState::Unreadable);
    assert_eq!(
        spec_state("asyncapi", b"asyncapi: 3.0.0\ninfo:\n  title: a\n"),
        SpecState::Readable
    );
    assert_eq!(
        spec_state("graphql", b"type Query { a: Int }"),
        SpecState::Readable
    );
    assert_eq!(spec_state("grpc", b"  \n"), SpecState::Unreadable);
    assert_eq!(spec_state("soap", b"x"), SpecState::Unknown);
}

/// T6: aliases, depth and size are bounded errors, not a hang.
#[test]
fn a_hostile_definition_is_a_bounded_error() {
    let bomb = "openapi: &a [x, x]\nb: &b [*a, *a]\nc: [*b, *b]\ninfo: {title: a}\npaths: {}\n";
    assert_eq!(
        spec_state("openapi", bomb.as_bytes()),
        SpecState::Unreadable
    );
    let deep = format!(
        "openapi: 3.1.0\ninfo: {{title: a}}\npaths: {}1{}\n",
        "[".repeat(300),
        "]".repeat(300)
    );
    assert_eq!(
        spec_state("openapi", deep.as_bytes()),
        SpecState::Unreadable
    );
    let big = format!("{OPENAPI}#{}", "x".repeat(MAX_DEFINITION));
    assert_eq!(spec_state("openapi", big.as_bytes()), SpecState::Unreadable);
    let two = format!("{OPENAPI}---\n{OPENAPI}");
    assert_eq!(spec_state("openapi", two.as_bytes()), SpecState::Unreadable);
}

/// T5: the entry holds the path or the link, never a byte of the definition.
#[test]
fn no_byte_of_a_definition_reaches_the_entry() {
    let inline = api(&api_doc(json!(format!("{OPENAPI}# secret-marker")))).unwrap();
    let entry = interface(&inline, spec_state("openapi", OPENAPI.as_bytes()));
    let text = serde_json::to_string(&entry).unwrap();
    assert!(
        !text.contains("secret-marker") && !text.contains("paths"),
        "{text}"
    );
    let rel = api(&api_doc(json!({ "$text": "./docs/openapi.json" }))).unwrap();
    assert_eq!(
        interface(&rel, SpecState::Readable).path.as_deref(),
        Some("docs/openapi.json")
    );
}

fn status(interfaces: &[SpecState], hosts: &[&str]) -> ComponentStatus {
    ComponentStatus {
        interfaces: interfaces
            .iter()
            .enumerate()
            .map(|(i, s)| Interface {
                name: format!("api-{i}"),
                type_: "openapi".into(),
                lifecycle: "production".into(),
                owner: "a".into(),
                path: None,
                link: None,
                spec: *s,
            })
            .collect(),
        exposed_hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        ..ComponentStatus::default()
    }
}

fn judged(s: &ComponentStatus) -> Vec<(String, CheckValue, String)> {
    InterfaceChecks
        .checks(s)
        .into_iter()
        .map(|c| (c.name, c.value, c.reason))
        .collect()
}

/// RFC 0008 §4.2, each line of the table for `api-spec` and `api-exposure`.
#[test]
fn each_value_of_the_two_checks() {
    use CheckValue::{Ok, Todo, Watch};
    use SpecState::{Readable, Unreadable};
    let c = |n: &str, v, r: &str| (n.to_owned(), v, r.to_owned());
    assert_eq!(judged(&status(&[], &[])), []);
    assert_eq!(
        judged(&status(&[], &["app-a.weebo.poc"])),
        [c(API_EXPOSURE, Watch, "NotDeclared")]
    );
    assert_eq!(
        judged(&status(&[Readable], &[])),
        [
            c(API_SPEC, Ok, "SpecReadable"),
            c(API_EXPOSURE, Watch, "NotExposed")
        ]
    );
    assert_eq!(
        judged(&status(&[Readable, SpecState::Unknown], &["a.weebo.poc"])),
        [
            c(API_SPEC, CheckValue::Unknown, "SpecNotRead"),
            c(API_EXPOSURE, Ok, "Exposed")
        ]
    );
    assert_eq!(
        judged(&status(&[SpecState::Unknown, Unreadable], &["a.weebo.poc"]))[0],
        c(API_SPEC, Todo, "SpecUnreadable")
    );
    assert_eq!(InterfaceChecks.tab(), Tab::Interfaces);
    assert_eq!(Tab::Interfaces.object(), crate::build::TabObject::Component);
}

/// RFC 0008 §6.5: a strict pattern; a rule not understood gives nothing.
#[test]
fn hosts_come_from_a_strict_match() {
    let h = |r: &str| match_hosts(r);
    assert_eq!(h("Host(`app-a.weebo.poc`)").unwrap(), ["app-a.weebo.poc"]);
    assert_eq!(
        h("Host(`A.weebo.poc`) && PathPrefix(`/api`) || Host(`admin.app-a.weebo.poc`)").unwrap(),
        ["a.weebo.poc", "admin.app-a.weebo.poc"]
    );
    assert_eq!(h("Host(`a.x`, `b.x`)").unwrap(), ["a.x", "b.x"]);
    assert_eq!(h("PathPrefix(`/x`)").unwrap(), Vec::<String>::new());
    assert_eq!(h("HostRegexp(`^.+$`)").unwrap(), Vec::<String>::new());
    for bad in [
        "Host(app.weebo.poc)",
        "Host(`*.weebo.poc`)",
        "Host(`a b`)",
        "Host(`a.x`",
        "!Host(`a.x`)",
        "! Host(`a.x`)",
        "XHost(`a.x`)",
        "Host(`-a.x`)",
        "Host(``)",
        "Host(`a..x`)",
    ] {
        assert_eq!(h(bad), None, "{bad}");
    }
    assert_eq!(h(&format!("Host(`{}`)", "a".repeat(1100))), None);
}

fn ingress(ns: &str, label: Option<&str>, rule: &str) -> serde_json::Value {
    let mut v = json!({ "metadata": { "name": "web", "namespace": ns },
                        "spec": { "routes": [ { "kind": "Rule", "match": rule },
                                              { "kind": "Rule", "match": "Host(`bad" } ] } });
    if let Some(l) = label {
        v["metadata"]["labels"] = json!({ LABEL_COMPONENT: l });
    }
    v
}

/// T12: a route ties to the project by its label, and only from a
/// namespace allowed to say so; a bad rule beside a good one is ignored.
#[test]
fn a_route_ties_only_by_its_label_from_an_allowed_namespace() {
    let routes: Vec<RouteView> = [
        ingress("team-a", Some("team-a.app-a"), "Host(`app-a.weebo.poc`)"),
        ingress(
            "traefik",
            Some("team-a.app-a"),
            "Host(`admin.app-a.weebo.poc`)",
        ),
        ingress("team-b", Some("team-a.app-a"), "Host(`spoof.weebo.poc`)"),
        ingress("team-a", None, "Host(`unlabelled.weebo.poc`)"),
        ingress("team-a", Some("team-a.other"), "Host(`other.weebo.poc`)"),
    ]
    .iter()
    .filter_map(route)
    .collect();
    assert_eq!(routes.len(), 5);
    let allowed = |ns: &str| ns == "team-a" || ns == "traefik";
    assert_eq!(
        exposed_hosts("team-a", "app-a", &routes, allowed),
        ["admin.app-a.weebo.poc", "app-a.weebo.poc"]
    );
    assert!(route(&json!({ "metadata": { "name": "Bad", "namespace": "x" } })).is_none());
}

/// T13: 40 routes of distinct hosts → 32 hosts at most.
#[test]
fn hosts_are_bounded() {
    let routes: Vec<serde_json::Value> = (0..40)
        .map(|i| json!({ "kind": "Rule", "match": format!("Host(`h{i}.weebo.poc`)") }))
        .collect();
    let r = route(&json!({ "metadata": { "name": "w", "namespace": "a" },
                          "spec": { "routes": routes } }))
    .unwrap();
    assert!(r.hosts.len() <= MAX_HOSTS);
}

/// RFC 0008 phase 4: the descriptor's `kind: API` documents reach the
/// hints, an invalid one only as a warning; 16 at most.
#[test]
fn the_descriptor_carries_its_apis() {
    let yaml = "kind: Component\nmetadata: {name: a}\nspec: {owner: weebo}\n---\nkind: API\nmetadata: {name: a-api}\nspec: {type: openapi, lifecycle: production, owner: weebo, definition: {$text: ./docs/openapi.json}}\n---\nkind: API\nmetadata: {name: b}\nspec: {type: openapi}\n";
    let p = descriptor::parse(yaml.as_bytes()).unwrap();
    assert_eq!(p.hints.apis.len(), 1);
    assert_eq!(p.hints.api_errors, ["kind: API #2: invalid spec.lifecycle"]);
    assert_eq!(p.ignored, 0);
    let many = format!(
        "kind: Component\nmetadata: {{name: a}}\nspec: {{owner: weebo}}\n{}",
        "---\nkind: API\nmetadata: {name: x}\nspec: {type: grpc, lifecycle: p, owner: o, definition: x}\n"
            .repeat(15)
    );
    let p = descriptor::parse(many.as_bytes()).unwrap();
    assert_eq!(p.hints.apis.len(), 15);
    assert!(p.hints.apis.len() <= MAX_INTERFACES);
}

/// RFC 0008 §7.3: `{component}` is encoded; anything but https is no link.
#[test]
fn the_dashboard_link_is_built_never_called() {
    let t = "https://clickstack.weebo.poc/search?service={component}";
    assert_eq!(
        dashboard_url(t, "app-a").as_deref(),
        Some("https://clickstack.weebo.poc/search?service=app-a")
    );
    assert_eq!(
        dashboard_url(t, "a&b=c d").as_deref(),
        Some("https://clickstack.weebo.poc/search?service=a%26b%3Dc%20d")
    );
    assert_eq!(dashboard_url("javascript:{component}", "x"), None);
    assert_eq!(dashboard_url("{component}", "https://evil"), None);
    assert_eq!(dashboard_url(t, &"a".repeat(3000)), None);
}
