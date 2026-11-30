//! RFC 0008 phase 2 in the pass: the root files of the first location, at
//! its head commit, the technologies and the `runtime-*` checks.

use catalog_api::{CheckValue, Support, TechSource};
use catalog_domain::technologies::eol;

use super::*;
use crate::technologies::{EolSettings, EolSource, Technologies};

const LOCK: &str = include_str!("../../../../domain/tests/fixtures/weebo-base.mise.lock");
const RUST: &str = include_str!("../../../../domain/tests/fixtures/eol-rust.json");
const NODE: &str = include_str!("../../../../domain/tests/fixtures/eol-nodejs.json");

/// endoflife.date, recorded; `up: false` cuts it (§6.P.12).
struct FakeEol {
    up: Mutex<bool>,
    calls: Mutex<Vec<String>>,
}

impl EolSource for &FakeEol {
    async fn product(&self, product: &str) -> Result<Vec<eol::EolRelease>, String> {
        self.calls.lock().unwrap().push(product.to_owned());
        if !*self.up.lock().unwrap() {
            return Err("transport error".into());
        }
        match product {
            "rust" => eol::parse(RUST.as_bytes()).map_err(|e| e.to_string()),
            "nodejs" => eol::parse(NODE.as_bytes()).map_err(|e| e.to_string()),
            _ => Err("HTTP 404".into()),
        }
    }
}

fn source() -> FakeEol {
    FakeEol {
        up: Mutex::new(true),
        calls: Mutex::default(),
    }
}

fn settings() -> EolSettings {
    EolSettings {
        refresh: SignedDuration::from_hours(24),
        max_age: SignedDuration::from_hours(24 * 7),
        grace_days: 90,
    }
}

fn root(f: &FakeForge, path: &str, answer: Result<FileRead, ForgeFailure>) {
    f.root
        .lock()
        .unwrap()
        .insert(format!("{IMAGE} {path}"), answer);
}

fn found(s: &str) -> Result<FileRead, ForgeFailure> {
    Ok(FileRead::Found(s.as_bytes().to_vec()))
}

fn status_of(s: &Store) -> ComponentStatus {
    s.components.lock().unwrap()[0].status.clone().unwrap()
}

fn check(s: &ComponentStatus, name: &str) -> Option<(CheckValue, String)> {
    s.checks
        .iter()
        .find(|c| c.name == name)
        .map(|c| (c.value, c.reason.clone()))
}

fn image_store() -> Store {
    store(vec![component(
        "team-weebo",
        "weebodevimage",
        &[IMAGE],
        &[],
    )])
}

/// §6.P.1 / §6.P.2: one entry per tool of `mise.lock` at its exact
/// version and one per image; `FROM rust:latest` → `runtime-pinned` to
/// watch. The files are read at the head commit, then not again while it
/// does not move; an unchanged status is not written again.
#[tokio::test]
async fn technologies_follow_the_head_commit() {
    let f = forge();
    root(&f, "mise.lock", found(LOCK));
    root(
        &f,
        "Containerfile",
        found("FROM rust:latest AS build\nFROM node:26-slim\n"),
    );
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(
        r.forge_calls, 6,
        "3 of RFC 0007, 1 tree page, the 2 files it lists"
    );
    let calls = f.calls.lock().unwrap().clone();
    assert!(calls.contains(&format!("tree {IMAGE} @a1b2c3d")));
    // RFC 0014: what the tree does not list is never asked.
    assert!(!calls.contains(&format!("root {IMAGE} .mise.toml @a1b2c3d")));
    let st = status_of(&s);
    let rust: Vec<(String, TechSource)> = st
        .technologies
        .iter()
        .filter(|t| t.name == "rust")
        .map(|t| (t.version.clone(), t.source))
        .collect();
    assert_eq!(
        rust,
        [
            ("1.99.1".into(), TechSource::MiseLock),
            ("latest".into(), TechSource::Containerfile)
        ]
    );
    assert_eq!(
        st.technologies
            .iter()
            .filter(|t| t.source == TechSource::MiseLock)
            .count(),
        13
    );
    assert_eq!(
        check(&st, "runtime-pinned"),
        Some((CheckValue::Watch, "Unpinned".into()))
    );
    // rust 1.99 ended on 2026-11-12: within the 90 days.
    assert_eq!(
        check(&st, "runtime-eol"),
        Some((CheckValue::Watch, "EolWithinGrace".into()))
    );
    assert_eq!(st.summary.unwrap().watch, 2);
    assert_eq!(*e.calls.lock().unwrap(), ["nodejs", "rust"]);
    assert_eq!(*s.writes.lock().unwrap(), 1);

    let r = pass.run(at("2026-11-29T21:15:00Z")).await;
    assert_eq!(r.forge_calls, 3, "same head: no root file read again");
    assert_eq!(*s.writes.lock().unwrap(), 1, "same status, no write");
    assert_eq!(e.calls.lock().unwrap().len(), 2, "the source once a day");

    f.heads.lock().unwrap().insert(IMAGE.into(), "e5f6".into());
    root(&f, "Containerfile", found("FROM rust:1.100\n"));
    let r = pass.run(at("2026-11-29T21:30:00Z")).await;
    assert_eq!(r.forge_calls, 6, "the head moved: read again");
    assert_eq!(
        check(&status_of(&s), "runtime-pinned"),
        Some((CheckValue::Ok, "Pinned".into()))
    );
}

/// §6.P.4: dev-cli's descriptor, `endoflife.date/products: rust@1.84` → a
/// rust 1.84 and a `runtime-eol` that is not « inconnu ».
#[tokio::test]
async fn the_annotation_of_dev_cli_is_judged() {
    let mut f = forge();
    f.files.insert(
        IMAGE.into(),
        FileRead::Found(
            include_bytes!("../../../../domain/tests/fixtures/dev-cli.catalog-info.yaml").to_vec(),
        ),
    );
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let st = status_of(&s);
    let t = &st.technologies[0];
    assert_eq!(
        (t.name.as_str(), t.version.as_str(), t.source, t.support),
        ("rust", "1.84", TechSource::Descriptor, Some(Support::Eol))
    );
    assert_eq!(
        check(&st, "runtime-eol"),
        Some((CheckValue::Todo, "EolPastGrace".into()))
    );
    // Nothing read from a file: no runtime-pinned line.
    assert_eq!(check(&st, "runtime-pinned"), None);
}

/// §6.P.12: the source cut keeps the last answer until `eol_max_age`
/// (no write before), then `runtime-eol` is « inconnu », never good.
#[tokio::test]
async fn a_cut_source_turns_unknown_at_max_age_never_good() {
    let f = forge();
    root(&f, "mise.toml", found("[tools]\nnode = \"26.12.0\"\n"));
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    pass.run(at("2026-11-20T00:00:00Z")).await;
    assert_eq!(
        check(&status_of(&s), "runtime-eol"),
        Some((CheckValue::Ok, "Maintained".into()))
    );
    *e.up.lock().unwrap() = false;
    let r = pass.run(at("2026-11-25T00:00:00Z")).await;
    assert!(
        r.errors.iter().any(|m| m.contains("end-of-life source")),
        "{:?}",
        r.errors
    );
    assert_eq!(*s.writes.lock().unwrap(), 1, "a failed read writes nothing");
    pass.run(at("2026-11-27T00:00:01Z")).await;
    let st = status_of(&s);
    assert_eq!(
        check(&st, "runtime-eol"),
        Some((CheckValue::Unknown, "NoAnswer".into()))
    );
    assert_eq!(st.technologies[0].support, Some(Support::Unknown));
    assert_eq!(st.summary.unwrap().ok, 1, "runtime-pinned only");
}

/// RFC 0008 §4.3: an unreadable file is ignored and said (`FileUnreadable`),
/// `Ready` stays true; a failing forge keeps the last technologies.
#[tokio::test]
async fn unreadable_files_warn_and_failures_keep_the_last_state() {
    let f = forge();
    root(&f, "mise.lock", found(LOCK));
    root(&f, "mise.toml", found("[tools"));
    root(&f, "Containerfile", Ok(FileRead::TooLarge));
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    let st = status_of(&s);
    assert_eq!(st.ready().unwrap().status, "True");
    let w = st
        .conditions
        .iter()
        .find(|c| c.type_ == reason::FILE_UNREADABLE)
        .unwrap();
    assert_eq!(
        w.message,
        "ignored: Containerfile: larger than 65536 bytes; mise.toml: unreadable TOML"
    );
    assert_eq!(st.technologies.len(), 13);

    f.heads.lock().unwrap().insert(IMAGE.into(), "e5f6".into());
    root(
        &f,
        "mise.lock",
        Err(ForgeFailure::Unreachable("HTTP 502".into())),
    );
    let r = pass.run(at("2026-11-29T21:15:00Z")).await;
    assert!(r.beats.is_empty(), "the forge failed: no beat");
    let after = status_of(&s);
    assert_eq!(after.technologies, st.technologies);
    assert_eq!(after.checks, st.checks);
    assert!(
        after
            .conditions
            .iter()
            .any(|c| c.type_ == reason::FILE_UNREADABLE)
    );
}

/// RFC 0008 §6.6, §13: the feature off reads no root file and leaves no
/// technology behind.
#[tokio::test]
async fn the_feature_off_reads_nothing_and_leaves_nothing() {
    let f = forge();
    root(&f, "mise.lock", found(LOCK));
    let mut c = component("team-weebo", "weebodevimage", &[IMAGE], &[]);
    let old = ComponentStatus {
        technologies: vec![catalog_api::Technology {
            name: "rust".into(),
            version: "1.84".into(),
            source: TechSource::MiseLock,
            product: None,
            support: None,
            eol_from: None,
            path: None,
        }],
        ..ComponentStatus::default()
    };
    c.status = Some(old);
    let s = store(vec![c]);
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>);
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 3);
    let st = status_of(&s);
    assert!(st.technologies.is_empty() && check(&st, "runtime-eol").is_none());
}

fn tree(f: &FakeForge, answer: Result<TreeAnswer, ForgeFailure>) {
    f.trees.lock().unwrap().insert(IMAGE.to_owned(), answer);
}

fn listed(paths: &[&str], pages: u32) -> Result<TreeAnswer, ForgeFailure> {
    Ok(TreeAnswer {
        read: TreeRead::Listed(
            paths
                .iter()
                .map(|p| catalog_domain::technologies::tree::TreeEntry {
                    path: (*p).to_owned(),
                    kind: "blob".into(),
                    mode: "100644".into(),
                })
                .collect(),
        ),
        pages,
    })
}

fn condition(s: &ComponentStatus, type_: &str) -> Option<String> {
    s.conditions
        .iter()
        .find(|c| c.type_ == type_)
        .map(|c| c.message.clone())
}

/// RFC 0014 §6.P.4: a file of a sub-folder is read and said by its path;
/// excluded folders are not; each page counts; a listed path that is gone
/// (`404`) is absent.
#[tokio::test]
async fn files_of_the_tree_are_read_by_their_path() {
    let f = forge();
    root(
        &f,
        "ui/package.json",
        found(r#"{"packageManager":"pnpm@10.33.0+sha512.x"}"#),
    );
    tree(
        &f,
        listed(
            &[
                "ui/package.json",
                "ui/node_modules/x/package.json",
                "gone/mise.lock",
            ],
            3,
        ),
    );
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 3 + 3 + 2, "RFC 0007, 3 tree pages, 2 files");
    let st = status_of(&s);
    let pnpm = st.technologies.iter().find(|t| t.name == "pnpm").unwrap();
    assert_eq!(
        (pnpm.version.as_str(), pnpm.source, pnpm.path.as_deref()),
        ("10.33.0", TechSource::PackageJson, Some("ui/package.json"))
    );
    assert!(
        !f.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.contains("node_modules"))
    );
    assert_eq!(condition(&st, reason::FILE_UNREADABLE), None);
}

/// RFC 0014 §4.3, T4: a tree too large falls back to the six root names,
/// said; more than 16 candidates are said too; both kept when the forge
/// is then skipped.
#[tokio::test]
async fn tree_answer_too_large_falls_back_to_root() {
    let f = forge();
    root(&f, "Containerfile", found("FROM rust:1.99\n"));
    tree(
        &f,
        Ok(TreeAnswer {
            read: TreeRead::TooLarge,
            pages: 1,
        }),
    );
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 3 + 1 + 6);
    let st = status_of(&s);
    assert!(condition(&st, reason::TREE_TRUNCATED).is_some());
    assert_eq!(st.technologies.len(), 1);

    let many: Vec<String> = (0..19).map(|i| format!("p{i:02}/package.json")).collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    tree(&f, listed(&refs, 1));
    f.heads
        .lock()
        .unwrap()
        .insert(IMAGE.to_owned(), "b2c3d4e".into());
    pass.run(at("2026-11-29T21:15:00Z")).await;
    let st = status_of(&s);
    assert_eq!(
        condition(&st, reason::TECH_FILES_TRUNCATED).as_deref(),
        Some("19 candidate files, 16 read (closest to the root)")
    );
    assert_eq!(condition(&st, reason::TREE_TRUNCATED), None);

    // The forge silent: the warning stays with the technologies.
    *f.repo.lock().unwrap() = BTreeMap::new();
    tree(&f, Err(ForgeFailure::Down("timeout".into())));
    f.heads
        .lock()
        .unwrap()
        .insert(IMAGE.to_owned(), "c3d4e5f".into());
    pass.run(at("2026-11-29T21:30:00Z")).await;
    assert!(condition(&status_of(&s), reason::TECH_FILES_TRUNCATED).is_some());
}

/// T8: a quota on the tree stops the read: no file asked, no fallback,
/// the last technologies kept.
#[tokio::test]
async fn tree_quota_stops_the_read() {
    let f = forge();
    root(&f, "mise.lock", found(LOCK));
    tree(
        &f,
        Err(ForgeFailure::Quota {
            retry_after_secs: Some(60),
        }),
    );
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    let r = pass.run(at("2026-11-29T21:00:00Z")).await;
    assert_eq!(r.forge_calls, 3 + 1);
    assert!(
        !f.calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.starts_with("root "))
    );
    assert!(status_of(&s).technologies.is_empty());
}

/// RFC 0014 §6.2: the selection is kept per commit apart from the files:
/// a read stopped by a quota after the tree resumes without listing it.
#[tokio::test]
async fn a_stopped_read_resumes_without_the_tree() {
    let f = forge();
    root(
        &f,
        "mise.lock",
        Err(ForgeFailure::Quota {
            retry_after_secs: Some(60),
        }),
    );
    let s = image_store();
    let e = source();
    let mut pass = ComponentPass::new(&s, vec![entry(&f)], None::<Mirrors<NoMirrors>>)
        .with_technologies(Some(Technologies::new(&e, settings())));
    pass.run(at("2026-11-29T21:00:00Z")).await;
    assert!(status_of(&s).technologies.is_empty());
    root(&f, "mise.lock", found(LOCK));
    f.calls.lock().unwrap().clear();
    pass.run(at("2026-11-29T23:00:00Z")).await;
    let calls = f.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|c| c.starts_with("tree ")), "{calls:?}");
    assert!(calls.contains(&format!("root {IMAGE} mise.lock @a1b2c3d")));
    assert_eq!(
        status_of(&s)
            .technologies
            .iter()
            .filter(|t| t.source == TechSource::MiseLock)
            .count(),
        13
    );
}
