use std::collections::BTreeMap;

use catalog_api::{CheckValue, Descriptor, Link};

use super::*;
use crate::build::{CheckProvider, StatusWriter, Tab};
use crate::interfaces::dashboard_url;

fn project() -> Vars<'static> {
    Vars {
        component: Some("weebo-portail"),
        namespace: Some("team-weebo"),
        team: Some("weebo"),
        system: Some("portail"),
        argocd_app: Some("weebo-portail"),
        repo: Some("weebo/weebo-portail"),
    }
}

#[test]
fn each_variable_is_filled() {
    let t =
        "https://tool.weebo.poc/{namespace}/{component}?t={team}&s={system}&a={argocdApp}&r={repo}";
    assert_eq!(
        link(t, &project()).as_deref(),
        Some(
            "https://tool.weebo.poc/team-weebo/weebo-portail?t=weebo&s=portail&a=weebo-portail&r=weebo%2Fweebo-portail"
        )
    );
}

#[test]
fn a_missing_variable_drops_the_link() {
    let brick = Vars {
        component: Some("dex"),
        argocd_app: Some("dex"),
        ..Vars::default()
    };
    assert_eq!(link("https://g.weebo.poc/d?ns={namespace}", &brick), None);
    assert_eq!(link("https://g.weebo.poc/d?t={team}", &brick), None);
    assert_eq!(
        link(
            "https://argo.weebo.poc/applications/argocd/{argocdApp}",
            &brick
        )
        .as_deref(),
        Some("https://argo.weebo.poc/applications/argocd/dex")
    );
    // Unknown at run time (refused at start anyway): dropped too.
    assert_eq!(link("https://g.weebo.poc/{nope}", &project()), None);
    assert_eq!(link("https://g.weebo.poc/{component", &project()), None);
}

/// T1: a `.` or `..` value would climb the path, even encoded.
#[test]
fn a_dot_segment_value_drops_the_link() {
    for bad in [".", "..", ""] {
        let v = Vars {
            system: Some(bad),
            ..project()
        };
        assert_eq!(link("https://g.weebo.poc/d/{system}/x", &v), None, "{bad}");
    }
    let v = Vars {
        system: Some("..."),
        ..project()
    };
    assert!(link("https://g.weebo.poc/d/{system}", &v).is_some());
}

/// T1: `/`, `?`, `#`, `@` of a value are encoded, never structure.
#[test]
fn hostile_values_are_encoded() {
    let v = Vars {
        system: Some("x/../admin?y=1#z"),
        ..project()
    };
    assert_eq!(
        link("https://g.weebo.poc/d?s={system}", &v).as_deref(),
        Some("https://g.weebo.poc/d?s=x%2F..%2Fadmin%3Fy%3D1%23z")
    );
    let v = Vars {
        component: Some("a\u{202E}b c"),
        ..project()
    };
    assert_eq!(
        link("https://g.weebo.poc/{component}", &v).as_deref(),
        Some("https://g.weebo.poc/a%E2%80%AEb%20c")
    );
}

/// T1: whatever the value, the host is the template's.
#[test]
fn a_variable_never_reaches_the_host() {
    assert!(!fixed_host("https://{component}.weebo.poc/"));
    assert!(!fixed_host("https://g.{team}/"));
    assert!(!fixed_host("https://user@g.weebo.poc/"));
    assert!(!fixed_host("https:///x"));
    assert!(!fixed_host("http://g.weebo.poc/"));
    assert!(fixed_host("https://g.weebo.poc/{component}"));
    assert!(fixed_host("https://g.weebo.poc:8443?x={component}"));
    let v = Vars {
        component: Some("evil.example/x"),
        ..project()
    };
    let built = link("https://g.weebo.poc/{component}", &v).unwrap();
    assert!(built.starts_with("https://g.weebo.poc/"));
    // A template without a host never becomes a link from a value.
    let v = Vars {
        component: Some("https://evil.example"),
        ..project()
    };
    assert_eq!(link("{component}", &v), None);
}

#[test]
fn a_link_without_any_variable_is_kept() {
    assert_eq!(
        link("https://g.weebo.poc/d/global", &Vars::default()).as_deref(),
        Some("https://g.weebo.poc/d/global")
    );
}

/// RFC 0018 §14: `{component}` alone gives what `dashboard_url()` gave.
#[test]
fn component_alone_is_the_old_dashboard_url() {
    let t = "https://clickstack.weebo.poc/search?service={component}";
    for name in ["app-a", "a&b=c d", "x.y_z~"] {
        let v = Vars {
            component: Some(name),
            ..Vars::default()
        };
        assert_eq!(link(t, &v), dashboard_url(t, name), "{name}");
    }
    assert_eq!(
        dashboard_url(t, "a&b=c d").as_deref(),
        Some("https://clickstack.weebo.poc/search?service=a%26b%3Dc%20d")
    );
}

#[test]
fn a_built_link_is_bounded() {
    let v = Vars {
        component: Some(&"a".repeat(3000)),
        ..Vars::default()
    };
    // The value outlives the `Vars` only inside this test.
    assert_eq!(link("https://g.weebo.poc/{component}", &v), None);
}

#[test]
fn variables_are_listed_in_order() {
    assert_eq!(
        variables("https://g/{a}/{b}?c={component}").unwrap(),
        ["a", "b", "component"]
    );
    assert!(variables("https://g/{a").is_none());
    assert!(variables("https://g/").unwrap().is_empty());
}

fn annotations(v: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(ANNOTATION_CONTACT.to_owned(), v.to_owned())])
}

/// T2: the contact is text; only the portal makes a link of it, and only
/// when it passes `safe_link`.
#[test]
fn a_contact_is_a_link_only_when_https() {
    let c = contact_of(&annotations(" https://chat.weebo.poc/channel/x ")).unwrap();
    assert_eq!(c, "https://chat.weebo.poc/channel/x");
    assert!(safe_link(&c).is_some());
    let c = contact_of(&annotations("javascript:alert(1)")).unwrap();
    assert!(safe_link(&c).is_none());
    let c = contact_of(&annotations("#weebo-astreinte sur le chat")).unwrap();
    assert!(safe_link(&c).is_none());
    assert_eq!(contact_of(&annotations("   ")), None);
    assert_eq!(contact_of(&BTreeMap::new()), None);
}

/// T2: no control nor format character (bidi, zero width), 256 at most.
#[test]
fn a_contact_has_no_format_character() {
    let c = contact_of(&annotations(
        "a\u{202E}b\u{200B}c\u{0007}d\u{FEFF}\u{E0041}",
    ))
    .unwrap();
    assert_eq!(c, "abcd");
    let long = contact_of(&annotations(&"é".repeat(300))).unwrap();
    assert_eq!(long.chars().count(), MAX_CONTACT);
}

fn descriptor(lifecycle: &str, links: &[(&str, &str)]) -> Descriptor {
    Descriptor {
        title: "x".into(),
        lifecycle: Some(lifecycle.into()),
        links: links
            .iter()
            .map(|(t, u)| Link {
                title: Some((*t).into()),
                url: (*u).into(),
            })
            .collect(),
        ..Descriptor::default()
    }
}

fn runbook_check(d: &Descriptor, deployed: bool) -> Vec<catalog_api::Check> {
    let mut w = StatusWriter::default();
    w.write(&Runbook, &RunbookFacts::of(d, deployed));
    w.into_parts().0
}

#[test]
fn runbook_check_in_production_only() {
    let with = descriptor(
        "production",
        &[
            ("Docs", "https://d/x"),
            (" RunBook ", "https://r/1"),
            ("runbook", "https://r/2"),
        ],
    );
    assert_eq!(runbook(&with), Some("https://r/1"));
    let c = runbook_check(&with, true);
    assert_eq!(c.len(), 1);
    assert_eq!(
        (c[0].value, c[0].reason.as_str()),
        (CheckValue::Ok, "RunbookDeclared")
    );

    let without = descriptor("production", &[("Docs", "https://d/x")]);
    let c = runbook_check(&without, true);
    assert_eq!(
        (c[0].value, c[0].reason.as_str()),
        (CheckValue::Watch, "RunbookMissing")
    );
    assert_ne!(c[0].value, CheckValue::Todo);

    // A prototype, or a project with no Argo CD facet: no check at all.
    assert!(runbook_check(&descriptor("experimental", &[]), true).is_empty());
    assert!(runbook_check(&without, false).is_empty());
    assert_eq!(Runbook.tab(), Tab::Deployment);
}

/// T5: the check reads the descriptor and the facets, nothing else.
#[test]
fn runbook_check_reads_the_descriptor_only() {
    let d = descriptor("production", &[]);
    assert_eq!(
        RunbookFacts::of(&d, true),
        RunbookFacts {
            production: true,
            deployed: true,
            declared: false
        }
    );
    // Its object is the Component, read by the project's readers.
    assert_eq!(Runbook.tab().object(), crate::build::TabObject::Component);
}
