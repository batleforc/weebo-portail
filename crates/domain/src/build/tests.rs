use std::collections::BTreeMap;

use catalog_api::{LocationRef, TabSpec};

use super::*;

const FORGEJO: &[u8] = include_bytes!("../../../testkit/fixtures/forgejo/statuses.json");
const GITHUB: &[u8] = include_bytes!("../../../testkit/fixtures/github/status.json");
const CHECK_RUNS: &[u8] = include_bytes!("../../../testkit/fixtures/github/check-runs.json");
const GITLAB: &[u8] = include_bytes!("../../../testkit/fixtures/gitlab/statuses.json");

fn names(s: &[CommitStatus]) -> Vec<(&str, StatusState, bool)> {
    s.iter()
        .map(|s| (s.name.as_str(), s.state, s.link.is_some()))
        .collect()
}

/// A commit without a status: `null` (or nothing) is an empty list, not a
/// refused answer.
#[test]
fn a_commit_without_status_is_an_empty_list() {
    for body in [r#"{"state":"","statuses":null}"#, r#"{"state":""}"#] {
        assert_eq!(parse_combined(body.as_bytes(), "h"), Ok(vec![]), "{body}");
    }
    assert_eq!(parse_check_runs(br#"{"check_runs":null}"#, "h"), Ok(vec![]));
}

/// The recorded answers of the three forges [R6][R7][R10], normalised.
#[test]
fn the_three_forges_answers_are_normalised() {
    let f = parse_combined(FORGEJO, "git.weebo.poc").unwrap();
    assert_eq!(
        names(&f),
        [
            ("build", StatusState::Failure, true),
            ("clippy", StatusState::Success, true),
            ("audit", StatusState::Success, true)
        ]
    );
    assert_eq!(f[0].date.as_deref(), Some("2026-11-29T19:58:00Z"));
    // GitHub: an external CI's link is not on the forge's host: dropped.
    let g = parse_combined(GITHUB, "github.com").unwrap();
    assert_eq!(names(&g), [("ci/woodpecker", StatusState::Success, false)]);
    let r = parse_check_runs(CHECK_RUNS, "github.com").unwrap();
    assert_eq!(
        names(&r),
        [
            ("build", StatusState::Failure, true),
            ("clippy", StatusState::Pending, true)
        ]
    );
    let l = parse_gitlab(GITLAB, "gitlab.com").unwrap();
    assert_eq!(
        names(&l),
        [
            ("build", StatusState::Failure, true),
            ("eslint", StatusState::Pending, true)
        ]
    );
}

/// Each state of each forge, closed: anything unknown is `other`, never
/// `success`.
#[test]
fn every_state_maps_and_the_unknown_is_never_success() {
    let one = |state: &str| {
        let body = format!(r#"{{"statuses":[{{"context":"x","state":"{state}"}}]}}"#);
        parse_combined(body.as_bytes(), "h").unwrap()[0].state
    };
    assert_eq!(one("success"), StatusState::Success);
    assert_eq!(one("failure"), StatusState::Failure);
    assert_eq!(one("error"), StatusState::Failure);
    assert_eq!(one("pending"), StatusState::Pending);
    assert_eq!(one("warning"), StatusState::Other);
    assert_eq!(one("SUCCESS"), StatusState::Other);
    let run = |status: &str, conclusion: &str| {
        let body = format!(
            r#"{{"check_runs":[{{"name":"x","status":"{status}","conclusion":{conclusion}}}]}}"#
        );
        parse_check_runs(body.as_bytes(), "h").unwrap()[0].state
    };
    assert_eq!(run("completed", "\"success\""), StatusState::Success);
    assert_eq!(run("completed", "\"timed_out\""), StatusState::Failure);
    assert_eq!(run("completed", "\"cancelled\""), StatusState::Other);
    assert_eq!(run("completed", "\"neutral\""), StatusState::Other);
    assert_eq!(run("queued", "null"), StatusState::Pending);
    let lab = |status: &str| {
        let body = format!(r#"[{{"name":"x","status":"{status}"}}]"#);
        parse_gitlab(body.as_bytes(), "h").unwrap()[0].state
    };
    assert_eq!(lab("success"), StatusState::Success);
    assert_eq!(lab("failed"), StatusState::Failure);
    assert_eq!(lab("manual"), StatusState::Pending);
    assert_eq!(lab("canceled"), StatusState::Other);
    assert_eq!(lab("skipped"), StatusState::Other);
}

/// T7: a status named `<script>` stays text (the portal escapes it), and a
/// link off the forge's host, with a user part, or not https is dropped.
#[test]
fn a_hostile_name_is_text_and_a_foreign_link_is_dropped() {
    let body = r#"{"statuses":[
        {"context":"<script>alert(1)</script>","state":"failure","target_url":"https://evil.example/x"},
        {"context":"a\u0000b\u001b[31m","state":"success","target_url":"https://git.weebo.poc@evil.example/"},
        {"context":"js","state":"success","target_url":"javascript:alert(1)"},
        {"context":"plain","state":"success","target_url":"http://git.weebo.poc/x"},
        {"context":"ok","state":"success","target_url":"https://GIT.weebo.poc/run/1"},
        {"context":"   ","state":"success"}
    ]}"#;
    let s = parse_combined(body.as_bytes(), "git.weebo.poc").unwrap();
    assert_eq!(s[0].name, "<script>alert(1)</script>");
    assert_eq!(s[1].name, "ab[31m");
    assert!(s.iter().take(4).all(|x| x.link.is_none()), "{s:?}");
    assert_eq!(s[4].link.as_deref(), Some("https://GIT.weebo.poc/run/1"));
    assert_eq!(s.len(), 5, "a blank name is no status");
}

/// T7, T13: bounded answers, bounded names, one entry per name.
#[test]
fn answers_and_names_are_bounded() {
    let big = vec![b' '; MAX_BYTES + 1];
    assert_eq!(parse_combined(&big, "h"), Err(StatusError::TooLarge));
    assert_eq!(parse_gitlab(b"<html>", "h"), Err(StatusError::Shape));
    assert_eq!(parse_check_runs(b"\"x\"", "h"), Err(StatusError::Shape));
    let many: Vec<String> = (0..100)
        .map(|i| format!(r#"{{"name":"job-{i}","status":"success"}}"#))
        .collect();
    let s = parse_gitlab(format!("[{}]", many.join(",")).as_bytes(), "h").unwrap();
    assert_eq!(s.len(), MAX_STATUSES);
    let long = format!(
        r#"[{{"name":"{}","status":"success","finished_at":"{}"}}]"#,
        "n".repeat(500),
        "d".repeat(500)
    );
    let s = parse_gitlab(long.as_bytes(), "h").unwrap();
    assert_eq!(s[0].name.len(), 128);
    assert_eq!(s[0].date.as_ref().map(String::len), Some(64));
    let twice = r#"[{"name":"a","status":"failed"},{"name":"a","status":"success"}]"#;
    assert_eq!(parse_gitlab(twice.as_bytes(), "h").unwrap().len(), 1);
}

fn facts(statuses: &[(&str, StatusState)]) -> BuildFacts {
    let mut s: Vec<CommitStatus> = statuses
        .iter()
        .map(|(n, st)| CommitStatus {
            name: (*n).into(),
            state: *st,
            lint: false,
            date: None,
            link: None,
        })
        .collect();
    classify(
        &mut s,
        &[
            "lint".into(),
            "clippy".into(),
            "eslint".into(),
            "fmt".into(),
        ],
    );
    BuildFacts {
        head: BuildHead {
            branch: "main".into(),
            commit: "a1b2c3d4e5f6".into(),
        },
        statuses: s,
    }
}

fn judged(f: &BuildFacts) -> Vec<(String, CheckValue, String)> {
    BuildChecks
        .checks(f)
        .into_iter()
        .map(|c| (c.name, c.value, c.reason))
        .collect()
}

/// Each value of the table of RFC 0008 §4.2 for `ci` and `lint`.
#[test]
fn ci_and_lint_follow_the_table() {
    use StatusState::{Failure, Other, Pending, Success};
    let ci = |v, r: &str| (CI.to_owned(), v, r.to_owned());
    let lint = |v, r: &str| (LINT.to_owned(), v, r.to_owned());
    assert_eq!(
        judged(&facts(&[("build", Failure), ("test", Pending)])),
        [ci(CheckValue::Todo, "Failing")]
    );
    assert_eq!(
        judged(&facts(&[("build", Pending), ("test", Success)])),
        [ci(CheckValue::Watch, "Pending")]
    );
    assert_eq!(
        judged(&facts(&[("build", Success), ("x", Other)])),
        [ci(CheckValue::Ok, "Passing")]
    );
    assert_eq!(
        judged(&facts(&[("build", Success), ("Clippy", Failure)])),
        [
            ci(CheckValue::Ok, "Passing"),
            lint(CheckValue::Todo, "Failing")
        ]
    );
    // A lint pending is not « à surveiller »: lint has no such line.
    assert_eq!(
        judged(&facts(&[("eslint", Pending)])),
        [lint(CheckValue::Ok, "Passing")]
    );
    // No status: no line (a project without CI).
    assert!(judged(&facts(&[])).is_empty());
    let message = BuildChecks
        .checks(&facts(&[("build", Failure)]))
        .remove(0)
        .message;
    assert_eq!(message, "failing on main (a1b2c3d): build");
}

/// T1, the invariant of §5.1: the Build checks go to the `CatalogBuild`
/// part, whatever else the writer holds.
#[test]
fn build_checks_never_reach_the_component() {
    let mut w = StatusWriter::default();
    w.for_tab(Tab::Code).push(Check {
        name: "mirror".into(),
        value: CheckValue::Ok,
        reason: "SameCommit".into(),
        message: String::new(),
    });
    let f = facts(&[
        ("build", StatusState::Failure),
        ("clippy", StatusState::Failure),
    ]);
    w.write(&BuildChecks, &f);
    let (component, build) = w.into_parts();
    assert_eq!(
        component
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["mirror"]
    );
    assert_eq!(
        build.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        [CI, LINT]
    );
    let status = build_status(Some(&f), build, false);
    assert_eq!((status.failed, status.pending), (Some(2), Some(0)));
    assert!(status.conditions.is_empty());
    // A refusal of the forge says so, and is not « no CI ».
    let refused = build_status(None, Vec::new(), true);
    assert_eq!(
        refused.conditions[0].type_,
        reason::FORGE_PERMISSION_MISSING
    );
    assert!(refused.statuses.is_empty() && refused.failed.is_none());
}

fn spec(
    visibility: Visibility,
    shared: &[&str],
    tab: Option<(Option<Visibility>, &[&str])>,
) -> ComponentSpec {
    ComponentSpec {
        locations: vec![LocationRef {
            forge: "forgejo".into(),
            slug: "team-a/app-a".into(),
        }],
        visibility,
        shared_with: shared.iter().map(|s| (*s).into()).collect(),
        tabs: tab
            .map(|(v, with)| {
                BTreeMap::from([(
                    "build".to_owned(),
                    TabSpec {
                        visibility: v,
                        shared_with: with.iter().map(|s| (*s).into()).collect(),
                    },
                )])
            })
            .unwrap_or_default(),
    }
}

/// T2: every branch of §5.2. The tab falls closed when nothing is set and
/// never goes past its project.
#[test]
fn a_tab_is_read_by_its_team_then_by_what_it_says_never_wider() {
    let known: BTreeSet<String> = ["a", "b", "c"].iter().map(|s| (*s).to_owned()).collect();
    let none = TabAccess::default();
    // Absent: the owning team alone.
    assert_eq!(
        tab_access(&spec(Visibility::Public, &[], None), "a", &known, "build"),
        none
    );
    // Team, shared with b on a public project: b, by name.
    let a = tab_access(
        &spec(
            Visibility::Public,
            &[],
            Some((Some(Visibility::Team), &["b"])),
        ),
        "a",
        &known,
        "build",
    );
    assert_eq!(
        (a.teams, a.wider, a.public),
        (vec!["b".to_owned()], vec![], false)
    );
    // On a Team project, b reads the tab only if it reads the project.
    let a = tab_access(
        &spec(Visibility::Team, &["b"], Some((None, &["b", "c", "a"]))),
        "a",
        &known,
        "build",
    );
    assert_eq!(
        (a.teams, a.wider),
        (vec!["b".to_owned()], vec!["c".to_owned()])
    );
    // An unknown team reads nothing.
    let a = tab_access(
        &spec(Visibility::Public, &[], Some((None, &["ghost"]))),
        "a",
        &known,
        "build",
    );
    assert_eq!((a.teams, a.wider), (vec![], vec!["ghost".to_owned()]));
    // Public on a public project: a copy; on a Team project (refused by the
    // schema anyway): no copy.
    assert!(
        tab_access(
            &spec(
                Visibility::Public,
                &[],
                Some((Some(Visibility::Public), &[]))
            ),
            "a",
            &known,
            "build"
        )
        .public
    );
    assert!(
        !tab_access(
            &spec(Visibility::Team, &[], Some((Some(Visibility::Public), &[]))),
            "a",
            &known,
            "build"
        )
        .public
    );
    // Another tab's setting is not this one's.
    assert_eq!(
        tab_access(
            &spec(Visibility::Public, &[], Some((None, &["b"]))),
            "a",
            &known,
            "operations"
        ),
        none
    );
    let w = wider_warning("build", &["c".into()]).unwrap();
    assert_eq!(
        w.message,
        "tabs.build.sharedWith names \"c\", which cannot read this project. No access granted to it."
    );
    assert!(wider_warning("build", &[]).is_none());
}

fn forges() -> Vec<ForgeView> {
    vec![ForgeView {
        id: "forgejo".into(),
        host: "git.weebo.poc".into(),
        allowed_owners: vec!["team-a".into(), "batleforc-org".into()],
    }]
}

fn app(labels: &[(&str, &str)], repo: &str, project: &str) -> ApplicationView {
    ApplicationView {
        destination_namespace: None,
        name: "angos".into(),
        namespace: "argocd".into(),
        repo_urls: vec![repo.into()],
        project: Some(project.into()),
        labels: labels
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        annotations: Default::default(),
        sync: None,
        health: None,
        sources: Vec::new(),
        deployed_at: None,
        images: Vec::new(),
    }
}

/// T14, decision V1: a labelled brick waits for its repository to confirm;
/// a global one needs a platform `AppProject`; anything off the configured
/// forges has no Build.
#[test]
fn which_brick_has_a_build() {
    let platform = vec!["infra".to_owned()];
    let repo = "https://git.weebo.poc/team-a/app-a.git";
    assert_eq!(
        brick_build(
            &app(&[(LABEL_OWNER, "b")], repo, "dev"),
            &forges(),
            &platform
        ),
        Some(BrickBuild::Team {
            team: "b".into(),
            location: LocationRef {
                forge: "forgejo".into(),
                slug: "team-a/app-a".into()
            }
        })
    );
    assert!(matches!(
        brick_build(&app(&[], repo, "infra"), &forges(), &platform),
        Some(BrickBuild::Global { .. })
    ));
    assert_eq!(
        brick_build(&app(&[], repo, "dev"), &forges(), &platform),
        None
    );
    assert_eq!(brick_build(&app(&[], repo, "infra"), &forges(), &[]), None);
    assert_eq!(
        brick_build(
            &app(&[(LABEL_OWNER, "b")], "https://github.com/x/y", "dev"),
            &forges(),
            &platform
        ),
        None
    );
    assert_eq!(
        brick_build(
            &app(
                &[(LABEL_OWNER, "b")],
                "https://git.weebo.poc/torvalds/linux",
                "dev"
            ),
            &forges(),
            &platform
        ),
        None
    );
}
