use std::cell::Cell;

use catalog_api::Visibility;

use super::*;

fn forges() -> Vec<ForgeView> {
    vec![ForgeView {
        id: "forgejo".into(),
        allowed_owners: vec!["batleforc-org".into(), "weebo-si-operator".into()],
    }]
}

fn loc(forge: &str, slug: &str) -> LocationRef {
    LocationRef {
        forge: forge.into(),
        slug: slug.into(),
    }
}

fn spec(locations: Vec<LocationRef>, shared_with: &[&str]) -> ComponentSpec {
    ComponentSpec {
        locations,
        visibility: Visibility::Team,
        shared_with: shared_with.iter().map(|s| (*s).into()).collect(),
    }
}

fn teams() -> BTreeSet<String> {
    ["weebo", "mobile"].iter().map(|s| (*s).into()).collect()
}

fn meta() -> RepoMeta {
    RepoMeta {
        private: false,
        default_branch: "main".into(),
        archived: false,
        url: Some("https://git.weebo.poc/batleforc-org/WeeboDevImage".into()),
    }
}

fn confirmed(title: &str) -> LocationRead {
    LocationRead::Confirmed {
        descriptor: Descriptor {
            title: title.into(),
            ..Descriptor::default()
        },
        meta: meta(),
        head: Some("a1b2c3d".into()),
    }
}

fn ready(s: &ComponentStatus) -> (&str, &str) {
    let c = s.ready().unwrap();
    (c.status.as_str(), c.reason.as_str())
}

const IMAGE: &str = "batleforc-org/WeeboDevImage";

/// T13: a Component outside a team namespace, or in a workspace one.
#[test]
fn outside_a_team_namespace_is_refused_without_reading() {
    let labels: BTreeMap<String, String> = [
        (LABEL_TEAM_NAMESPACE.to_owned(), "weebo".to_owned()),
        (LABEL_WORKSPACE_NAMESPACE.to_owned(), "true".to_owned()),
    ]
    .into();
    assert_eq!(team_of(&labels), None);
    assert_eq!(team_of(&BTreeMap::new()), None);
    let empty: BTreeMap<String, String> = [(LABEL_TEAM_NAMESPACE.to_owned(), String::new())].into();
    assert_eq!(team_of(&empty), None);
    let s = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &[]),
        None,
        &forges(),
        &teams(),
        |_| panic!("no forge is read for a refused namespace"),
        None,
    );
    assert_eq!(ready(&s), ("False", reason::NOT_A_TEAM_NAMESPACE));
    assert_eq!((s.team, s.descriptor, s.locations.len()), (None, None, 0));
}

/// §6.P.6, T8: an unknown forge or an owner outside `allowed_owners` is
/// never asked; in any position.
#[test]
fn a_location_not_allowed_is_never_read() {
    for bad in [
        loc("github", "torvalds/linux"),
        loc("forgejo", "torvalds/linux"),
        loc("forgejo", "../x"),
    ] {
        let calls = Cell::new(0_u32);
        let s = evaluate(
            &spec(vec![loc("forgejo", IMAGE), bad.clone()], &[]),
            Some("weebo"),
            &forges(),
            &teams(),
            |_| {
                calls.set(calls.get().saturating_add(1));
                Some(confirmed("x"))
            },
            None,
        );
        assert_eq!(
            ready(&s),
            ("False", reason::LOCATION_NOT_ALLOWED),
            "{bad:?}"
        );
        assert_eq!(calls.get(), 0, "{bad:?}");
        assert!(s.descriptor.is_none() && s.locations.is_empty());
    }
}

/// §6.P.2: a confirmed first location fills the status.
#[test]
fn a_confirmed_declaration_is_ready_with_its_locations() {
    let s = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &["mobile"]),
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(confirmed("weebodevimage")),
        None,
    );
    assert_eq!(ready(&s), ("True", reason::READY));
    assert_eq!(s.team.as_deref(), Some("weebo"));
    assert_eq!(s.descriptor.unwrap().title, "weebodevimage");
    let l = &s.locations[0];
    assert!(l.confirmed);
    assert_eq!(l.head.as_deref(), Some("a1b2c3d"));
    assert_eq!(l.visibility.as_deref(), Some("public"));
    assert_eq!(s.conditions.len(), 1);
}

/// T5 / §6.P.5, first location: another team's repository, or no
/// descriptor → OwnerNotConfirmed, nothing of the repository written.
#[test]
fn declaring_another_teams_repository_teaches_nothing() {
    for (read, why) in [
        (
            LocationRead::NotConfirmed("names \"weebo\" as owner, not \"mobile\".".into()),
            reason::OWNER_NOT_CONFIRMED,
        ),
        (
            LocationRead::NotConfirmed("no catalog-info.yaml".into()),
            reason::OWNER_NOT_CONFIRMED,
        ),
        (
            LocationRead::Invalid("unreadable YAML".into()),
            reason::DESCRIPTOR_INVALID,
        ),
    ] {
        let previous = ComponentStatus {
            descriptor: Some(Descriptor::default()),
            locations: vec![LocationStatus::default()],
            ..ComponentStatus::default()
        };
        let s = evaluate(
            &spec(vec![loc("forgejo", IMAGE)], &[]),
            Some("mobile"),
            &forges(),
            &teams(),
            |_| Some(read.clone()),
            Some(&previous),
        );
        assert_eq!(ready(&s), ("False", why));
        // Closed: even what was there before is emptied (RFC 0007 §10.2).
        assert_eq!(s.descriptor, None);
        assert!(s.locations.is_empty());
        assert_eq!(s.team.as_deref(), Some("mobile"));
    }
}

/// T5 / §6.P.5, second location: listed with `confirmed: false` and no
/// field, a warning, Ready stays true.
#[test]
fn a_second_location_not_confirmed_is_listed_empty() {
    let other = loc("forgejo", "weebo-si-operator/weebo-forgejo");
    let s = evaluate(
        &spec(vec![loc("forgejo", IMAGE), other.clone()], &[]),
        Some("weebo"),
        &forges(),
        &teams(),
        |l| {
            Some(if l == &other {
                LocationRead::NotConfirmed("names \"mobile\"".into())
            } else {
                confirmed("x")
            })
        },
        None,
    );
    assert_eq!(ready(&s), ("True", reason::READY));
    assert_eq!(s.locations[1], unconfirmed(&other));
    assert!(s.locations[1].head.is_none() && s.locations[1].visibility.is_none());
    let warn = s
        .conditions
        .iter()
        .find(|c| c.type_ == reason::LOCATION_NOT_CONFIRMED)
        .unwrap();
    assert!(warn.message.contains("weebo-si-operator/weebo-forgejo"));
}

/// Table of forge answers (RFC 0007 §4.3): a forge that does not answer
/// keeps the last state; only Ready changes.
#[test]
fn an_unreachable_forge_keeps_the_last_state() {
    let first = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &[]),
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(confirmed("weebodevimage")),
        None,
    );
    for read in [Some(LocationRead::Unreachable("HTTP 503".into())), None] {
        let s = evaluate(
            &spec(vec![loc("forgejo", IMAGE)], &[]),
            Some("weebo"),
            &forges(),
            &teams(),
            |_| read.clone(),
            Some(&first),
        );
        assert_eq!(ready(&s), ("False", reason::FORGE_UNREACHABLE));
        assert_eq!(s.descriptor, first.descriptor);
        assert_eq!(s.locations, first.locations);
    }
}

#[test]
fn an_unknown_shared_team_is_a_warning() {
    let s = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &["mobile", "ghost"]),
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(confirmed("x")),
        None,
    );
    assert_eq!(ready(&s), ("True", reason::READY));
    let warn = s
        .conditions
        .iter()
        .find(|c| c.type_ == reason::UNKNOWN_TEAM)
        .unwrap();
    assert_eq!(warn.message, "ignored in sharedWith: ghost");
}

#[test]
fn confirmation_reads_the_owner() {
    let yaml = include_bytes!("../../tests/fixtures/weebodevimage.catalog-info.yaml");
    assert!(matches!(
        confirm(Some(yaml), "weebo", "f:a/b"),
        Confirmation::Confirmed(_)
    ));
    match confirm(Some(yaml), "mobile", "forgejo:a/b") {
        Confirmation::NotConfirmed(m) => {
            assert_eq!(
                m,
                "catalog-info.yaml of forgejo:a/b names \"weebo\" as owner, not \"mobile\"."
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        confirm(None, "weebo", "f:a/b"),
        Confirmation::NotConfirmed(_)
    ));
    assert!(matches!(
        confirm(Some(b"a: &x 1\nb: *x"), "weebo", "f:a/b"),
        Confirmation::Invalid(_)
    ));
}

fn user(email: Option<&str>, team: &str, active: bool) -> UserView {
    UserView {
        email: email.map(Into::into),
        team: Some(team.into()),
        active,
    }
}

/// T6: for each combination of `sharedWith`, the rights are exactly the
/// expected ones; inactive users, users without e-mail, unknown teams and
/// the owner team itself give nothing more.
#[test]
fn grants_follow_shared_with_exactly() {
    let users = vec![
        user(Some("max@weebo.internal"), "weebo", true),
        user(Some("old@weebo.internal"), "weebo", false),
        user(None, "weebo", true),
        user(Some("m@weebo.internal"), "mobile", true),
    ];
    let known = teams();
    let none = grants("weebo", &[], &users, &known);
    assert_eq!(
        none.team_readers,
        vec!["labsso:max@weebo.internal".to_owned()]
    );
    assert!(none.shares.is_empty());

    for (shared, expected) in [
        (vec![], vec![]),
        (vec!["mobile"], vec!["labsso:m@weebo.internal"]),
        (vec!["ghost"], vec![]),
        (vec!["weebo"], vec![]),
        (
            vec!["mobile", "ghost", "weebo"],
            vec!["labsso:m@weebo.internal"],
        ),
    ] {
        let g = grants(
            "weebo",
            &[(
                "weebodevimage".into(),
                shared.iter().map(|s| (*s).into()).collect(),
            )],
            &users,
            &known,
        );
        let got: Vec<&str> = g
            .shares
            .iter()
            .flat_map(|s| s.subjects.iter().map(String::as_str))
            .collect();
        assert_eq!(got, expected, "{shared:?}");
        assert!(g.shares.iter().all(|s| s.component == "weebodevimage"));
    }
    // A team with no active member with an e-mail: no binding at all.
    assert!(
        grants("mobile", &[], &[user(None, "mobile", true)], &known)
            .team_readers
            .is_empty()
    );
}

#[test]
fn undeclared_mirrors_are_discovered() {
    let mirrors = vec![
        MirrorView {
            owner: "batleforc-org".into(),
            name: "WeeboDevImage".into(),
        },
        MirrorView {
            owner: "batleforc-org".into(),
            name: "weebo_os".into(),
        },
        MirrorView {
            owner: "x".into(),
            name: "../y".into(),
        },
    ];
    let declared: BTreeSet<(String, String)> = [(
        "forgejo".to_owned(),
        "batleforc-org/weebodevimage".to_owned(),
    )]
    .into();
    let found = discovered("forgejo", &mirrors, &declared);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "forgejo.batleforc-org.weebo-os");
    assert_eq!(found[0].1.locations[0].slug, "batleforc-org/weebo_os");
}
