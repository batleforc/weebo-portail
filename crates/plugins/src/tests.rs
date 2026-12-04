use super::*;

const FAKE: &str = r#"
id: fake
title: Factice
provides:
  tabs: [{ id: onglet, title: Onglet, on: component }]
  checks: [fake, fake-gate]
needs:
  egress: [{ from: config.url }]
  rbac: [{ apiGroups: [wgpolicyk8s.io], resources: [policyreports], verbs: [list] }]
  secrets: [token_file]
config:
  type: object
  additionalProperties: false
  required: [url]
  properties:
    url: { type: string }
    token_file: { type: string }
metrics: [weebo_plugin_fake_requests_total]
"#;

struct Fake(&'static str);
struct Nothing;
impl Running for Nothing {}

impl Plugin for Fake {
    fn manifest_yaml(&self) -> &'static str {
        self.0
    }
    fn start(&self, _: &toml::Table) -> Result<Box<dyn Running>, PluginError> {
        Ok(Box::new(Nothing))
    }
}

static FAKE_PLUGIN: Fake = Fake(FAKE);
static REGISTRY: &[&dyn Plugin] = &[&FAKE_PLUGIN];

fn conf(text: &str) -> Result<Vec<Enabled>, PluginError> {
    let table: toml::Table = toml::from_str(text).unwrap();
    configure(REGISTRY, &table)
}

#[test]
fn the_registry_of_the_repository_is_valid() {
    manifests(PLUGINS).unwrap();
    assert!(configure(PLUGINS, &toml::Table::new()).unwrap().is_empty());
}

#[test]
fn absent_or_off_is_off_and_unchecked() {
    assert!(conf("").unwrap().is_empty());
    assert!(
        conf("[fake]\nenabled = false\nnope = 1\n")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn on_with_valid_keys_starts() {
    let on = conf(
        "[fake]\nenabled = true\nurl = \"https://sonar.weebo.poc\"\ntoken_file = \"/run/secrets/plugins/fake/token_file\"\n",
    )
    .unwrap();
    assert_eq!(on.len(), 1);
    assert!(!on[0].config.contains_key("enabled"));
    on[0].start().unwrap();
}

#[test]
fn bad_configurations_are_refused_with_the_id_and_the_key() {
    for (text, says) in [
        ("[nope]\nenabled = true\n", "plugins.nope"),
        ("[fake]\nenabled = \"yes\"\n", "enabled"),
        ("[fake]\nenabled = true\n", "url"),
        (
            "[fake]\nenabled = true\nurl = \"https://a.b\"\nextra = 1\n",
            "extra",
        ),
        (
            "[fake]\nenabled = true\nurl = \"http://sonar.weebo.poc\"\n",
            "url: https://",
        ),
        (
            "[fake]\nenabled = true\nurl = \"https://x@sonar\"\n",
            "url: https://",
        ),
        (
            "[fake]\nenabled = true\nurl = \"https://a.b\"\ntoken_file = \"/run/secrets/plugins/fake/../other/t\"\n",
            "token_file",
        ),
        (
            "[fake]\nenabled = true\nurl = \"https://a.b\"\ntoken_file = \"/run/secrets/plugins/other/t\"\n",
            "token_file",
        ),
    ] {
        let err = conf(text)
            .err()
            .unwrap_or_else(|| panic!("accepted: {text}"));
        assert!(err.to_string().contains(says), "{text}: {err}");
    }
    // An in-cluster http source is fine (T3, as RFC 0019).
    conf("[fake]\nenabled = true\nurl = \"http://sonar.tools.svc:9000\"\n").unwrap();
}

#[test]
fn manifests_breaking_a_rule_are_refused() {
    for (from, to) in [
        ("id: fake", "id: Fake"),
        ("checks: [fake, fake-gate]", "checks: [argocd]"),
        ("checks: [fake, fake-gate]", "checks: [fake, fake]"),
        (
            "weebo_plugin_fake_requests_total",
            "weebo_catalog_requests_total",
        ),
        ("verbs: [list]", "verbs: [list, delete]"),
        ("resources: [policyreports]", "resources: [secrets]"),
        ("resources: [policyreports]", "resources: ['*']"),
        ("from: config.url", "from: config.nope"),
        ("secrets: [token_file]", "secrets: [nope]"),
        ("additionalProperties: false", "additionalProperties: true"),
        ("title: Onglet", "title: ''"),
        ("on: component", "on: page"),
        ("metrics:", "unknown_key: 1\nmetrics:"),
    ] {
        let yaml = FAKE.replace(from, to);
        assert_ne!(yaml, FAKE, "{from}");
        assert!(Manifest::parse(&yaml).is_err(), "{to}");
    }
    let twice: &[&dyn Plugin] = &[&FAKE_PLUGIN, &FAKE_PLUGIN];
    assert!(manifests(twice).is_err());
}

/// RFC 0020 §6.1: the chart's copies (`task recu`) are the manifests of the
/// registry, no more, no less.
#[test]
fn manifests_match_the_chart() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/charts/weebo-portail/plugins"
    );
    let mut copies: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".yaml") && !n.starts_with('_'))
                .collect()
        })
        .unwrap_or_default();
    copies.sort();
    let mut ids: Vec<String> = Vec::new();
    for p in PLUGINS {
        let m = Manifest::parse(p.manifest_yaml()).unwrap();
        let copy = std::fs::read_to_string(format!("{dir}/{}.yaml", m.id)).unwrap_or_default();
        assert_eq!(copy, p.manifest_yaml(), "{}: run task recu", m.id);
        ids.push(format!("{}.yaml", m.id));
    }
    ids.sort();
    assert_eq!(copies, ids, "run task recu");
}

const SOURCE: &str = r#"
id: am-like
title: Source d'alertes
provides:
  sources: [{ port: alerts, kind: am-like, token: true }]
"#;
static SOURCE_PLUGIN: Fake = Fake(SOURCE);
static CLASH: Fake = Fake(
    r#"
id: clash
title: Doublon
provides:
  sources: [{ port: alerts, kind: gatus }]
"#,
);

/// RFC 0020 §6.3: the core's kinds, then the enabled plugins'; a plugin
/// never takes a core kind.
#[test]
fn kinds_are_the_cores_then_the_enabled_plugins() {
    let core = kinds(Port::Alerts, &[]).unwrap();
    let names: Vec<(&str, bool)> = core.iter().map(|k| (k.kind.as_str(), k.token)).collect();
    assert_eq!(
        names,
        [
            ("alertmanager", true),
            ("grafana", true),
            ("gatus", false),
            ("uptime-kuma", true)
        ]
    );
    assert_eq!(kinds(Port::Eol, &[]).unwrap()[0].kind, "endoflife");

    let registry: &[&dyn Plugin] = &[&SOURCE_PLUGIN, &CLASH];
    let on = |t: &str| configure(registry, &toml::from_str(t).unwrap());
    assert_eq!(
        kinds(Port::Alerts, &on("").unwrap()).unwrap().len(),
        4,
        "off: not brought"
    );
    let with = kinds(Port::Alerts, &on("[am-like]\nenabled = true\n").unwrap()).unwrap();
    let last = with.last().unwrap();
    assert_eq!(
        (last.kind.as_str(), last.token, last.plugin.as_deref()),
        ("am-like", true, Some("am-like"))
    );
    assert!(on("[clash]\nenabled = true\n").is_err());
}

/// The chart reads the same table (task recu copies it).
#[test]
fn the_chart_has_the_core_kinds() {
    let copy = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../deploy/charts/weebo-portail/plugins/_kinds.yaml"
    ))
    .unwrap_or_default();
    assert_eq!(copy, CORE_KINDS, "run task recu");
}

/// RFC 0020 §6.7: each offer rule a manifest declares has its code, and
/// sets paths under `spec.` only.
#[test]
fn declared_offer_rules_exist() {
    for p in PLUGINS {
        let m = Manifest::parse(p.manifest_yaml()).unwrap();
        for o in &m.provides.offers {
            let rule = p.offer_behavior(&o.id);
            assert!(rule.is_some(), "{}.{}: no code", m.id, o.id);
            for (path, _) in rule.map_or(&[][..], |r| r.server_set()) {
                assert!(path.starts_with("spec."), "{}.{}: {path}", m.id, o.id);
            }
        }
        assert!(p.offer_behavior("nope").is_none());
    }
}

/// RFC 0020 §6.9, §11: the generated parts of the docs are up to date.
#[test]
fn the_generated_docs_match_the_manifests() {
    use crate::docs::{METRICS_MARK, PLUGINS_MARK, metrics_table, plugins_table, splice};
    let all = manifests(PLUGINS).unwrap();
    for (file, mark, body) in [
        ("plugins.md", PLUGINS_MARK, plugins_table(&all)),
        ("metriques.md", METRICS_MARK, metrics_table(&all)),
    ] {
        let path = format!("{}/../../docs/{file}", env!("CARGO_MANIFEST_DIR"));
        let doc = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            splice(&doc, mark, &body).as_deref(),
            Some(doc.as_str()),
            "{file}: run task recu"
        );
    }
    assert_eq!(
        splice("a<!-- m:start -->\nold<!-- m:end -->b", "m", "new\n").as_deref(),
        Some("a<!-- m:start -->\nnew\n<!-- m:end -->b")
    );
    assert_eq!(splice("no marks", "m", "x"), None);
}
