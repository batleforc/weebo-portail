use std::cell::Cell;

use catalog_api::Visibility;

use super::*;

fn forges() -> Vec<ForgeView> {
    vec![
        ForgeView {
            id: "forgejo".into(),
            host: "git.weebo.poc".into(),
            allowed_owners: vec!["batleforc-org".into(), "weebo-si-operator".into()],
        },
        ForgeView {
            id: "github".into(),
            host: "github.com".into(),
            allowed_owners: vec!["batleforc".into()],
        },
    ]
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
        tabs: Default::default(),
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
        protected: Some(true),
        hints: Hints::default(),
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

/// An owner written with capitals in `allowed_owners` allows the lower-case
/// location read from a repository URL.
#[test]
fn allowed_owners_ignore_case() {
    let mut forges = forges();
    forges[0].allowed_owners = vec!["Batleforc-Org".into()];
    let id = forges[0].id.clone();
    assert!(allowed(&loc(&id, "batleforc-org/weebo"), &forges).is_ok());
    assert!(allowed(&loc(&id, "other/weebo"), &forges).is_err());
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

/// RFC 0014 §4.3: relations are written as read; the dropped ones are a
/// warning that an unreachable forge keeps, with the relations.
#[test]
fn relations_are_written_and_their_warnings_kept() {
    let yaml = "kind: Component\nmetadata: {name: weebo-si}\nspec:\n  owner: weebo\n  dependsOn: [weebodevimage, 'x y']\n";
    let Confirmation::Confirmed(descriptor, hints) = confirm(Some(yaml.as_bytes()), "weebo", "l")
    else {
        panic!("confirmed");
    };
    let read = LocationRead::Confirmed {
        descriptor,
        meta: meta(),
        head: None,
        protected: None,
        hints,
    };
    let s = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &[]),
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(read.clone()),
        None,
    );
    assert_eq!(s.relations.len(), 1);
    assert_eq!(s.relations[0].name, "weebodevimage");
    let warned = |s: &ComponentStatus| {
        s.conditions
            .iter()
            .any(|c| c.type_ == reason::RELATION_INVALID && c.message.contains("dependsOn[1]"))
    };
    assert!(warned(&s));
    let kept = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &[]),
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(LocationRead::Unreachable("HTTP 503".into())),
        Some(&s),
    );
    assert_eq!(kept.relations, s.relations);
    assert!(warned(&kept));
    assert_eq!(ready(&kept), ("False", reason::FORGE_UNREACHABLE));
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
        Confirmation::Confirmed(..)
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
    assert_eq!(none.bindings(), 1, "the team's readers only");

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
        assert_eq!(g.bindings(), 1 + expected.len().min(1), "{shared:?}");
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
            clone_addr: None,
        },
        MirrorView {
            owner: "batleforc-org".into(),
            name: "weebo_os".into(),
            clone_addr: None,
        },
        MirrorView {
            owner: "x".into(),
            name: "../y".into(),
            clone_addr: None,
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

fn located_at(forge: &str, slug: &str, head: &str) -> LocationStatus {
    LocationStatus {
        forge: forge.into(),
        slug: slug.into(),
        confirmed: true,
        head: Some(head.into()),
        ..LocationStatus::default()
    }
}

fn image_links() -> Vec<MirrorLink> {
    mirror_links(
        "forgejo",
        &[MirrorView {
            owner: "batleforc-org".into(),
            name: "WeeboDevImage".into(),
            clone_addr: Some("https://github.com/batleforc/WeeboDevImage.git".into()),
        }],
        &forges(),
    )
}

/// A clone URL becomes a location only on a configured forge's host, with
/// a slug (T8): no other host, no path that is not `owner/repo`.
#[test]
fn a_clone_url_is_a_location_of_a_configured_forge_only() {
    assert_eq!(
        location_of_url("https://github.com/batleforc/WeeboDevImage.git", &forges()),
        Some(loc("github", "batleforc/weebodevimage"))
    );
    for bad in [
        "https://evil.com/batleforc/x",
        "https://github.com/a/b/c",
        "https://github.com/../x",
        "file:///etc/passwd",
    ] {
        assert_eq!(location_of_url(bad, &forges()), None, "{bad}");
    }
    assert_eq!(image_links().len(), 1);
}

/// RFC 0007 §4.2: both sides of a mirror, the descriptor's annotations;
/// never outside `allowed_owners`, never twice, never a declared one.
#[test]
fn candidates_come_from_mirrors_and_annotations_and_are_allowed() {
    let hints = Hints {
        github: Slug::parse("batleforc/WeeboDevImage").ok(),
        locations: vec![
            loc("github", "torvalds/linux"),
            loc("gitlab", "batleforc/x"),
            loc("github", "batleforc/dev-cli"),
        ],
        ..Hints::default()
    };
    let got = candidates(&[loc("forgejo", IMAGE)], &hints, &image_links(), &forges());
    assert_eq!(
        got,
        [
            loc("github", "batleforc/weebodevimage"),
            loc("github", "batleforc/dev-cli")
        ]
    );
    // The other way round: a declared GitHub repository gains its mirror.
    let got = candidates(
        &[loc("github", "batleforc/WeeboDevImage")],
        &Hints::default(),
        &image_links(),
        &forges(),
    );
    assert_eq!(got, [loc("forgejo", IMAGE)]);
}

/// T5: an attached location that does not confirm the team is not listed,
/// and nothing of it is kept; a confirmed one is.
#[test]
fn an_attached_location_is_listed_only_once_confirmed() {
    let mut status = evaluate(
        &spec(vec![loc("forgejo", IMAGE)], &[]),
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(confirmed("image")),
        None,
    );
    let other = loc("github", "batleforc/other");
    let mine = loc("github", "batleforc/weebodevimage");
    attach(
        &mut status,
        &[other.clone(), mine.clone()],
        |l| {
            Some(if *l == other {
                LocationRead::NotConfirmed("names mobile".into())
            } else {
                confirmed("x")
            })
        },
        None,
    );
    let listed: Vec<&str> = status.locations.iter().map(|l| l.slug.as_str()).collect();
    assert_eq!(listed, [IMAGE, "batleforc/weebodevimage"]);
    assert!(
        !status
            .conditions
            .iter()
            .any(|c| c.type_ == reason::LOCATION_NOT_CONFIRMED)
    );
    // Attaching again to a kept status does not list it twice.
    attach(&mut status, &[mine], |_| None, None);
    assert_eq!(status.locations.len(), 2);
}

/// §6.P.4 (equivalent): a commit on GitHub before the mirror's pass → the
/// mirror is behind github, the check « à surveiller »; after it, « bon ».
#[test]
fn the_mirror_check_follows_the_heads() {
    let mut status = ComponentStatus {
        locations: vec![
            located_at("github", "batleforc/weebodevimage", "new"),
            located_at("forgejo", IMAGE, "old"),
        ],
        ..ComponentStatus::default()
    };
    let check = mirror_check(&mut status, &image_links()).unwrap();
    assert_eq!(
        (check.value, check.reason.as_str()),
        (CheckValue::Watch, "NotSameCommit")
    );
    assert_eq!(
        check.message,
        "forgejo:batleforc-org/WeeboDevImage is behind github:batleforc/weebodevimage"
    );
    assert_eq!(
        status.locations[1].mirror_of.as_deref(),
        Some("github:batleforc/weebodevimage")
    );
    assert_eq!(
        status.locations[1].behind.as_deref(),
        Some("github:batleforc/weebodevimage")
    );
    assert_eq!(status.locations[0].behind, None);

    status.locations[1].head = Some("new".into());
    let check = mirror_check(&mut status, &image_links()).unwrap();
    assert_eq!(check.value, CheckValue::Ok);
    assert_eq!(status.locations[1].behind, None);

    // Two plain locations: compared with the first; one location, no check.
    let mut two = ComponentStatus {
        locations: vec![
            located_at("github", "batleforc/a", "1"),
            located_at("forgejo", IMAGE, "2"),
        ],
        ..ComponentStatus::default()
    };
    let check = mirror_check(&mut two, &[]).unwrap();
    assert!(
        check
            .message
            .contains("is not at the commit of github:batleforc/a")
    );
    two.locations.truncate(1);
    assert_eq!(mirror_check(&mut two, &[]), None);
    // An unconfirmed location never counts.
    let mut hidden = ComponentStatus {
        locations: vec![
            located_at("github", "batleforc/a", "1"),
            LocationStatus {
                head: Some("2".into()),
                ..unconfirmed(&loc("forgejo", IMAGE))
            },
        ],
        ..ComponentStatus::default()
    };
    assert_eq!(mirror_check(&mut hidden, &[]), None);
}

/// §6.P.14 / V11: two teams, one name, two copies; too long, none; only a
/// confirmed public declaration is published.
#[test]
fn copies_are_named_per_namespace_and_only_for_confirmed_public_projects() {
    assert_eq!(
        copy_name("team-weebo", "app").as_deref(),
        Some("team-weebo.app")
    );
    assert_ne!(
        copy_name("team-weebo", "app"),
        copy_name("team-mobile", "app")
    );
    assert_eq!(copy_name("team-weebo", &"a".repeat(250)), None);
    let mut public = spec(vec![loc("forgejo", IMAGE)], &[]);
    public.visibility = Visibility::Public;
    let ok = evaluate(
        &public,
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(confirmed("x")),
        None,
    );
    assert!(published(&public, &ok));
    assert!(!published(&spec(vec![loc("forgejo", IMAGE)], &[]), &ok));
    let refused = evaluate(
        &public,
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(LocationRead::NotConfirmed("no".into())),
        Some(&ok),
    );
    assert!(!published(&public, &refused));
    // The forge does not answer: the last state, and the copy, are kept.
    let kept = evaluate(
        &public,
        Some("weebo"),
        &forges(),
        &teams(),
        |_| Some(LocationRead::Unreachable("HTTP 404".into())),
        Some(&ok),
    );
    assert!(published(&public, &kept));
}
