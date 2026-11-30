use super::*;

const TOML: &str = include_str!("../../tests/fixtures/weebo-base.mise.toml");
const LOCK: &str = include_str!("../../tests/fixtures/weebo-base.mise.lock");
const CONTAINERFILE: &str = include_str!("../../tests/fixtures/from-lines.txt");
const RUST: &str = include_str!("../../tests/fixtures/eol-rust.json");

fn date(s: &str) -> Date {
    s.parse().unwrap()
}

fn names(entries: &[Entry]) -> Vec<String> {
    entries.iter().map(|(n, v)| format!("{n}={v}")).collect()
}

/// R1: weebo-base's `mise.toml` asks `latest`; its `mise.lock` pins.
#[test]
fn the_real_mise_files_parse() {
    let toml = parse_mise_toml(TOML.as_bytes()).unwrap();
    assert!(names(&toml).contains(&"rust=latest".to_owned()));
    assert!(names(&toml).contains(&"node=26".to_owned()));
    let lock = parse_mise_lock(LOCK.as_bytes()).unwrap();
    assert!(names(&lock).contains(&"rust=1.99.1".to_owned()));
    assert!(names(&lock).contains(&"node=26.12.0".to_owned()));
    assert!(names(&lock).contains(&"github:batleforc/weebo-skillsagent=0.5.0".to_owned()));
    assert_eq!(lock.len(), 13);
}

#[test]
fn mise_toml_shapes_and_core_prefix() {
    let t = "[tools]\n\"core:python\" = [\"3.12\", \"3.11\"]\ngo = { version = \"1.22\" }\nbad = 3\nempty = \"\"\n[env]\nX = 1\n";
    assert_eq!(
        names(&parse_mise_toml(t.as_bytes()).unwrap()),
        ["python=3.12", "go=1.22"]
    );
    assert!(parse_mise_toml(b"").unwrap().is_empty());
    assert!(parse_mise_toml(b"tools = 1").unwrap().is_empty());
}

/// R1: the `FROM` forms found locally; aliases, scratch, variables, other
/// registries and languages not in the table are ignored.
#[test]
fn from_lines_keep_known_images_only() {
    let got = parse_containerfile(CONTAINERFILE.as_bytes()).unwrap();
    assert_eq!(
        names(&got),
        [
            "rust=1.98-slim-bookworm",
            "node=24-slim",
            "rust=1.100-slim-trixie",
            "golang=digest"
        ]
    );
    assert_eq!(
        names(&parse_containerfile(b"FROM rust\nFROM rust:latest AS x\n").unwrap()),
        ["rust=latest", "rust=latest"]
    );
    assert!(
        parse_containerfile(b"FROM\nFROM localhost:5000/rust:1\n")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_annotation_names_known_products_only() {
    assert_eq!(
        names(&parse_annotation(
            "rust@1.84, nodejs@20 ,evil@1, rust@../x, python@"
        )),
        ["rust=1.84", "nodejs=20"]
    );
    assert_eq!(
        parse_annotation(&vec!["rust@1"; 20].join(",")).len(),
        MAX_ANNOTATED
    );
}

/// T6: past the bounds, a file is a bounded error, never a panic.
#[test]
fn hostile_files_are_bounded_errors() {
    let big = vec![b'a'; MAX_FILE + 1];
    for f in [parse_mise_toml, parse_mise_lock, parse_containerfile] {
        assert_eq!(f(&big), Err(FileError::TooLarge));
        assert_eq!(f(&[0xff, 0xfe]), Err(FileError::NotUtf8));
    }
    assert_eq!(parse_mise_toml(b"[tools\nx="), Err(FileError::Toml));
    let deep = format!("a = {}{}", "[".repeat(30_000), "]".repeat(30_000));
    assert!(parse_mise_toml(deep.as_bytes()).is_err());
    let deep = format!("a = {}1{}", "{b=".repeat(20_000), "}".repeat(20_000));
    assert!(parse_mise_lock(deep.as_bytes()).is_err());
    let many: String = (0..200).map(|i| format!("t{i} = \"1\"\n")).collect();
    let t = parse_mise_toml(format!("[tools]\n{many}").as_bytes()).unwrap();
    assert_eq!(t.len(), MAX_TECHNOLOGIES);
    let long = format!("[tools]\nrust = \"{}\"\n", "1".repeat(65));
    assert!(parse_mise_toml(long.as_bytes()).unwrap().is_empty());
    let froms = "FROM rust:1\n".repeat(100);
    assert_eq!(
        parse_containerfile(froms.as_bytes()).unwrap().len(),
        MAX_TECHNOLOGIES
    );
}

fn files() -> Files {
    let mut f = Files::default();
    f.add_root(TechFile::MiseLock, Some(LOCK.as_bytes()));
    f.add_root(TechFile::MiseToml, Some(TOML.as_bytes()));
    f.add_root(TechFile::Containerfile, Some(CONTAINERFILE.as_bytes()));
    f.add_root(TechFile::Dockerfile, None);
    f
}

/// §6.P.1: one entry per tool of `mise.lock` at its exact version, one per
/// image; a tool of both mise files is listed once.
#[test]
fn every_lock_tool_and_image_is_listed_once() {
    let techs = collect(&files(), &[]);
    let rust: Vec<String> = techs
        .iter()
        .filter(|t| t.name == "rust")
        .map(|t| format!("{} {:?}", t.version, t.source))
        .collect();
    assert_eq!(
        rust,
        [
            "1.99.1 MiseLock",
            "1.98-slim-bookworm Containerfile",
            "1.100-slim-trixie Containerfile"
        ]
    );
    let lock = techs
        .iter()
        .filter(|t| t.source == TechSource::MiseLock)
        .count();
    assert_eq!(lock, 13);
    assert!(techs.iter().all(|t| t.source != TechSource::MiseToml));
    let node = techs.iter().find(|t| t.name == "node").unwrap();
    assert_eq!(node.product.as_deref(), Some("nodejs"));
    assert_eq!(techs.iter().find(|t| t.name == "jq").unwrap().product, None);
}

#[test]
fn an_unreadable_file_is_ignored_and_said() {
    let mut f = Files::default();
    f.add_root(TechFile::MiseToml, Some(b"[tools"));
    f.too_large(TechFile::Containerfile.path());
    assert!(collect(&f, &[]).is_empty());
    assert_eq!(
        f.unreadable,
        [
            "mise.toml: unreadable TOML",
            "Containerfile: larger than 65536 bytes"
        ]
    );
}

/// §6.P.2: `FROM rust:latest` → to watch; a `latest` tool absent from
/// `mise.lock` too; pinned → good; nothing read → no check.
#[test]
fn runtime_pinned_watches_latest() {
    let mut f = Files::default();
    f.add_root(TechFile::Containerfile, Some(b"FROM rust:latest\n"));
    let c = runtime_pinned(&collect(&f, &[])).unwrap();
    assert_eq!(
        (c.value, c.reason.as_str()),
        (CheckValue::Watch, "Unpinned")
    );
    assert_eq!(c.message, "rust latest (Containerfile)");
    let mut f = Files::default();
    f.add_root(TechFile::MiseToml, Some(TOML.as_bytes()));
    let c = runtime_pinned(&collect(&f, &[])).unwrap();
    assert_eq!(c.value, CheckValue::Watch);
    assert!(!c.message.contains("node 26"), "{}", c.message);
    assert!(
        c.message
            .starts_with("cargo-binstall latest (mise.toml); claude latest (mise.toml);")
    );
    assert!(c.message.ends_with("(and 3 more)"), "{}", c.message);
    let mut f = Files::default();
    f.add_root(TechFile::MiseLock, Some(LOCK.as_bytes()));
    f.add_root(TechFile::MiseToml, Some(TOML.as_bytes()));
    assert_eq!(
        runtime_pinned(&collect(&f, &[])).unwrap().value,
        CheckValue::Ok
    );
    assert_eq!(runtime_pinned(&collect(&Files::default(), &[])), None);
    let only_annotation = collect(&Files::default(), &parse_annotation("rust@1.84"));
    assert_eq!(runtime_pinned(&only_annotation), None);
}

fn rust_releases() -> Vec<EolRelease> {
    eol::parse(RUST.as_bytes()).unwrap()
}

#[test]
fn a_version_finds_its_cycle() {
    let r = rust_releases();
    assert_eq!(cycle_of("1.99.1", &r).unwrap().name, "1.99");
    assert_eq!(cycle_of("1.100-slim-trixie", &r).unwrap().name, "1.100");
    assert_eq!(cycle_of("1.84", &r).unwrap().name, "1.84");
    assert!(cycle_of("1.8", &r).is_none());
    assert!(cycle_of("1.840", &r).is_none());
}

/// §6.P.4: dev-cli's annotation `rust@1.84` gives a rust 1.84, judged: to
/// do, past 90 days of end of life — not « inconnu ».
#[test]
fn the_annotation_is_judged_past_its_grace() {
    let r = rust_releases();
    let mut techs = collect(&files(), &parse_annotation("rust@1.84"));
    let c = runtime_eol(
        &mut techs,
        |p| (p == "rust").then_some(r.as_slice()),
        date("2026-11-29"),
        90,
    )
    .unwrap();
    assert_eq!(
        (c.value, c.reason.as_str()),
        (CheckValue::Todo, "EolPastGrace")
    );
    assert_eq!(
        c.message,
        "rust 1.84 (catalog-info.yaml) end of life since 2025-02-20"
    );
    let annotated = techs
        .iter()
        .find(|t| t.source == TechSource::Descriptor)
        .unwrap();
    assert_eq!(annotated.support, Some(Support::Eol));
    // The annotation wins for rust: the lock's rust is listed, not judged.
    let locked = techs
        .iter()
        .find(|t| t.name == "rust" && t.source == TechSource::MiseLock)
        .unwrap();
    assert_eq!((locked.product.as_deref(), locked.support), (None, None));
}

#[test]
fn runtime_eol_values() {
    let r = rust_releases();
    let judge = |version: &str, today: &str| {
        let mut t = vec![tech("rust", version, TechSource::MiseLock)];
        runtime_eol(&mut t, |_| Some(r.as_slice()), date(today), 90).map(|c| (c.value, c.reason))
    };
    assert_eq!(
        judge("1.100.0", "2026-11-29"),
        Some((CheckValue::Ok, "Maintained".into()))
    );
    assert_eq!(
        judge("1.99.1", "2026-11-29"),
        Some((CheckValue::Watch, "EolWithinGrace".into()))
    );
    assert_eq!(
        judge("1.99.1", "2027-02-11"),
        Some((CheckValue::Todo, "EolPastGrace".into()))
    );
    assert_eq!(
        judge("1.99.1", "2027-02-10"),
        Some((CheckValue::Watch, "EolWithinGrace".into()))
    );
    assert_eq!(
        judge("0.9", "2026-11-29"),
        Some((CheckValue::Unknown, "UnknownVersion".into()))
    );
    assert_eq!(judge("latest", "2026-11-29"), None);
    let mut none: Vec<Technology> = vec![tech("jq", "1.8.2", TechSource::MiseLock)];
    assert_eq!(
        runtime_eol(&mut none, |_| Some(r.as_slice()), date("2026-11-29"), 90),
        None
    );
}

/// §6.P.12: without an answer from the source, « inconnu », never good.
#[test]
fn no_answer_is_unknown_never_good() {
    let mut techs = collect(&files(), &[]);
    let c = runtime_eol(&mut techs, |_| None, date("2026-11-29"), 90).unwrap();
    assert_eq!(
        (c.value, c.reason.as_str()),
        (CheckValue::Unknown, "NoAnswer")
    );
    let judged: Vec<&Technology> = techs.iter().filter(|t| t.support.is_some()).collect();
    assert_eq!(judged.len(), 5, "rust, node of the lock, three images");
    assert!(judged.iter().all(|t| t.support == Some(Support::Unknown)));
}

/// T13: 65 technologies are bounded to 64.
#[test]
fn technologies_are_bounded() {
    let entries = |file, path: &str, e: Vec<Entry>| FileEntries {
        path: path.into(),
        file,
        entries: e,
    };
    let f = Files {
        read: vec![
            entries(
                TechFile::MiseLock,
                "mise.lock",
                (0..40).map(|i| (format!("a{i}"), "1".into())).collect(),
            ),
            entries(
                TechFile::Containerfile,
                "Containerfile",
                (0..40).map(|_| ("rust".into(), "1".into())).collect(),
            ),
        ],
        ..Files::default()
    };
    let techs = collect(&f, &parse_annotation("rust@1"));
    assert_eq!(techs.len(), MAX_TECHNOLOGIES);
    // RFC 0014 §6.1: the annotation comes first, so it is never cut.
    assert_eq!(techs[0].source, TechSource::Descriptor);
}

/// RFC 0014 §6.1: files of several folders, `mise.toml` paired with the
/// `mise.lock` of its own folder only, the path said when not at the root.
#[test]
fn files_of_several_folders_keep_their_path() {
    let mut f = Files::default();
    f.add_root(
        TechFile::MiseLock,
        Some(b"[[tools.node]]\nversion = \"24.1.0\"\n"),
    );
    f.add(
        "ui/mise.toml",
        TechFile::MiseToml,
        Some(b"[tools]\nnode = \"latest\"\n"),
    );
    f.add(
        "crates/x/Containerfile",
        TechFile::Containerfile,
        Some(b"FROM rust:latest\n"),
    );
    f.add(
        "Containerfile",
        TechFile::Containerfile,
        Some(b"FROM rust:1.99\n"),
    );
    let got: Vec<(String, String, Option<String>)> = collect(&f, &[])
        .into_iter()
        .map(|t| (t.name, t.version, t.path))
        .collect();
    assert_eq!(
        got,
        [
            ("node".into(), "24.1.0".into(), None),
            ("rust".into(), "1.99".into(), None),
            ("node".into(), "latest".into(), Some("ui/mise.toml".into())),
            (
                "rust".into(),
                "latest".into(),
                Some("crates/x/Containerfile".into())
            ),
        ]
    );
    let c = runtime_pinned(&collect(&f, &[])).unwrap();
    assert!(
        c.message.contains("rust latest (crates/x/Containerfile)"),
        "{}",
        c.message
    );
}

/// RFC 0014 §6.1: two keys; the `+sha512` suffix dropped; an exact engine
/// judged, a range listed without a product.
#[test]
fn package_json_gives_its_tool_and_engine() {
    let pj = br#"{"packageManager":"pnpm@10.33.0+sha512.abcdef","engines":{"node":">=20"},"dependencies":{"x":"1"}}"#;
    assert_eq!(
        parse_package_json(pj).unwrap(),
        [
            ("pnpm".into(), "10.33.0".into()),
            ("node".into(), ">=20".into())
        ]
    );
    let mut f = Files::default();
    f.add("ui/package.json", TechFile::PackageJson, Some(pj));
    f.add(
        "b/package.json",
        TechFile::PackageJson,
        Some(br#"{"engines":{"node":"22.11.0"}}"#),
    );
    let products: Vec<Option<String>> = collect(&f, &[]).into_iter().map(|t| t.product).collect();
    assert_eq!(products, [None, None, Some("nodejs".into())]);
    assert_eq!(parse_package_json(b"{}").unwrap(), []);
}

/// T5: hostile `package.json` is a bounded error or bounded entries.
#[test]
fn hostile_package_json_is_a_bounded_error() {
    assert_eq!(parse_package_json(b"{"), Err(FileError::Json));
    assert_eq!(parse_package_json(&[0xff]), Err(FileError::NotUtf8));
    let big = format!("{{\"a\":\"{}\"}}", "x".repeat(MAX_FILE));
    assert_eq!(parse_package_json(big.as_bytes()), Err(FileError::TooLarge));
    let long = format!(
        r#"{{"packageManager":"pnpm@{}","engines":{{"node":["20"]}}}}"#,
        "9".repeat(65)
    );
    assert_eq!(parse_package_json(long.as_bytes()).unwrap(), []);
    let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    assert!(parse_package_json(deep.as_bytes()).is_err());
    let control = br#"{"packageManager":"pnpm@1\u0000"}"#;
    assert_eq!(parse_package_json(control).unwrap(), []);
}
