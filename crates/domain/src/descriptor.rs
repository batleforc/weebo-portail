//! The `catalog-info.yaml` of a repository (RFC 0007 §4.1, §7.3, threat T7):
//! YAML from the Internet, read strictly and within bounds. 64 KiB, 16
//! documents, no anchor nor alias, every kept string bounded. Only
//! `kind: Component` is read; the other documents are counted and ignored.

use std::collections::BTreeMap;

use catalog_api::{
    Descriptor, Link, LocationRef, MAX_RELATIONS, Relation, RelationKind, RelationType, safe_link,
};
use serde::Deserialize;

use crate::slug::Slug;

pub const MAX_BYTES: usize = 64 * 1024;
pub const MAX_DOCUMENTS: usize = 16;
const MAX_TITLE: usize = 253;
const MAX_TEXT: usize = 1024;
const MAX_WORD: usize = 63;
const MAX_TAGS: usize = 32;
const MAX_LINKS: usize = 16;
const MAX_URL: usize = 2048;
/// Most locations a descriptor may name (as many as a declaration holds).
pub const MAX_HINTS: usize = 8;
/// Backstage's annotation for the GitHub repository of a project [R15].
pub const ANNOTATION_GITHUB: &str = "github.com/project-slug";
/// `"<forge>:<owner>/<repo>,…"`: other locations of the project (RFC 0007 §4.2).
pub const ANNOTATION_LOCATIONS: &str = "catalog.weebo.io/locations";

/// Why a descriptor cannot be read (reason `DescriptorInvalid`). The text
/// names the rule, never the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DescriptorError {
    TooLarge,
    Yaml(String),
    Invalid(&'static str),
}

impl std::fmt::Display for DescriptorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(f, "larger than {MAX_BYTES} bytes"),
            Self::Yaml(e) => write!(f, "unreadable YAML: {e}"),
            Self::Invalid(what) => write!(f, "invalid field: {what}"),
        }
    }
}

/// What a readable descriptor says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// `spec.owner` of the first `kind: Component`; `None` without one.
    pub owner: Option<String>,
    pub descriptor: Option<Descriptor>,
    /// Documents of another kind, ignored.
    pub ignored: usize,
    /// Other locations the descriptor names: attached to the project only
    /// once their own descriptor confirms the team (RFC 0007 §4.2).
    pub hints: Hints,
}

/// Locations named by a descriptor's annotations. A malformed entry is
/// dropped, never followed (threat T8): the slug is a [`Slug`], the forge
/// an id of the configuration, the host of `github` that of a forge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hints {
    /// `github.com/project-slug`, for the forge whose host is `github.com`.
    pub github: Option<Slug>,
    /// `catalog.weebo.io/locations`, 8 at most.
    pub locations: Vec<LocationRef>,
    /// `endoflife.date/products` (RFC 0008 §4.2): `(product, cycle)`.
    pub eol: Vec<crate::technologies::Entry>,
    /// The `kind: API` documents (RFC 0008 phase 4), 16 at most, read from
    /// the descriptor of the first location only.
    pub apis: Vec<crate::interfaces::ApiDecl>,
    /// The `kind: API` documents refused, by the field that failed
    /// (warning `InterfaceInvalid`).
    pub api_errors: Vec<String>,
    /// `dependsOn`, `consumesApis`, `providesApis` (RFC 0014 §4.2), in
    /// that order, 32 at most.
    pub relations: Vec<Relation>,
    /// Keys and elements dropped, each said (warning `RelationInvalid`).
    pub relation_errors: Vec<String>,
    /// Well-formed relations declared, kept or not (`RelationsTruncated`
    /// past 32).
    pub relations_declared: usize,
}

fn forge_id(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && s.len() <= 63
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn hints(annotations: &BTreeMap<String, serde_json::Value>) -> Hints {
    let text = |k: &str| annotations.get(k).and_then(serde_json::Value::as_str);
    Hints {
        github: text(ANNOTATION_GITHUB).and_then(|s| Slug::parse(s.trim()).ok()),
        locations: text(ANNOTATION_LOCATIONS)
            .unwrap_or_default()
            .split(',')
            .filter_map(|entry| {
                let (forge, slug) = entry.trim().split_once(':')?;
                let slug = Slug::parse(slug).ok()?;
                forge_id(forge).then(|| LocationRef {
                    forge: forge.to_owned(),
                    slug: slug.to_string(),
                })
            })
            .take(MAX_HINTS)
            .collect(),
        eol: text(crate::technologies::ANNOTATION_EOL)
            .map(crate::technologies::parse_annotation)
            .unwrap_or_default(),
        ..Hints::default()
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Doc {
    metadata: Meta,
    spec: Spec,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Meta {
    name: Option<String>,
    title: Option<String>,
    description: Option<String>,
    tags: Vec<String>,
    links: Vec<RawLink>,
    /// Values of any shape: only two string keys are read.
    annotations: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawLink {
    url: String,
    title: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Spec {
    #[serde(rename = "type")]
    type_: Option<String>,
    lifecycle: Option<String>,
    owner: Option<String>,
    system: Option<String>,
    /// Any shape: a malformed one is dropped and said, never refused
    /// (RFC 0014 §4.3).
    #[serde(rename = "dependsOn", deserialize_with = "present")]
    depends_on: Option<serde_json::Value>,
    #[serde(rename = "consumesApis", deserialize_with = "present")]
    consumes_apis: Option<serde_json::Value>,
    #[serde(rename = "providesApis", deserialize_with = "present")]
    provides_apis: Option<serde_json::Value>,
}

/// A key written as `null` is still present (« not a list »), unlike an
/// absent one.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(d).map(Some)
}

/// A Backstage name part: `[A-Za-z0-9._-]`, 1 to 63 characters.
fn backstage_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_WORD
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `[<kind>:][<namespace>/]<name>` (Backstage). The namespace is the team;
/// `default` or absent is the declaring team, and a `resource` has none.
/// Kinds other than component, resource and api are refused.
pub fn entity_ref(
    raw: &str,
    default_kind: RelationKind,
) -> Option<(RelationKind, Option<String>, String)> {
    let (kind, rest) = match raw.split_once(':') {
        Some((k, rest)) => (
            match k.to_ascii_lowercase().as_str() {
                "component" => RelationKind::Component,
                "resource" => RelationKind::Resource,
                "api" => RelationKind::Api,
                _ => return None,
            },
            rest,
        ),
        None => (default_kind, raw),
    };
    let (team, name) = match rest.split_once('/') {
        Some((ns, name)) => (Some(ns), name),
        None => (None, rest),
    };
    if !backstage_word(name) || team.is_some_and(|t| !backstage_word(t)) {
        return None;
    }
    let team = team
        .filter(|t| kind != RelationKind::Resource && !t.eq_ignore_ascii_case("default"))
        .map(str::to_owned);
    Some((kind, team, name.to_owned()))
}

/// The three relation keys, in order. A key that is not a list is ignored,
/// an element that is not a reference dropped, each said.
fn relations(spec: &Spec, hints: &mut Hints) {
    let keys = [
        (
            "dependsOn",
            &spec.depends_on,
            RelationType::DependsOn,
            RelationKind::Component,
        ),
        (
            "consumesApis",
            &spec.consumes_apis,
            RelationType::ConsumesApi,
            RelationKind::Api,
        ),
        (
            "providesApis",
            &spec.provides_apis,
            RelationType::ProvidesApi,
            RelationKind::Api,
        ),
    ];
    for (key, value, type_, default_kind) in keys {
        let Some(value) = value else { continue };
        let Some(items) = value.as_array() else {
            hints
                .relation_errors
                .push(format!("{key} is not a list: ignored"));
            continue;
        };
        for (i, item) in items.iter().enumerate() {
            match item
                .as_str()
                .and_then(|r| entity_ref(r.trim(), default_kind))
            {
                Some((kind, team, name)) => {
                    hints.relations_declared = hints.relations_declared.saturating_add(1);
                    if hints.relations.len() < MAX_RELATIONS {
                        hints.relations.push(Relation {
                            type_,
                            kind,
                            team,
                            name,
                        });
                    }
                }
                None => {
                    // The element as text, bounded and escaped: never markup.
                    let shown: String = item
                        .as_str()
                        .map_or_else(|| item.to_string(), str::to_owned)
                        .chars()
                        .take(64)
                        .collect();
                    hints.relation_errors.push(format!(
                        "{key}[{i}] {shown:?} is not a valid reference: dropped"
                    ));
                }
            }
        }
    }
}

fn bounded(
    value: Option<String>,
    max: usize,
    what: &'static str,
) -> Result<Option<String>, DescriptorError> {
    match value {
        Some(v) if v.chars().count() > max => Err(DescriptorError::Invalid(what)),
        other => Ok(other),
    }
}

pub fn parse(bytes: &[u8]) -> Result<Parsed, DescriptorError> {
    if bytes.len() > MAX_BYTES {
        return Err(DescriptorError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| DescriptorError::Invalid("not UTF-8"))?;
    let options = serde_saphyr::options! {
        budget: serde_saphyr::budget! {
            max_aliases: 0,
            max_anchors: 0,
            max_documents: MAX_DOCUMENTS,
            max_depth: 32,
        },
    };
    let docs: Vec<serde_json::Value> = serde_saphyr::from_multiple_with_options(text, options)
        .map_err(|e| DescriptorError::Yaml(first_line(&e.to_string())))?;
    if docs.len() > MAX_DOCUMENTS {
        return Err(DescriptorError::Invalid("more than 16 documents"));
    }
    let mut ignored = 0_usize;
    let mut component = None;
    let mut apis = Vec::new();
    let mut api_errors = Vec::new();
    for doc in docs {
        let kind = doc.get("kind").and_then(serde_json::Value::as_str);
        if kind == Some("Component") && component.is_none() {
            component = Some(doc);
        } else if kind == Some("API") {
            // RFC 0008 §4.3: an invalid one gets no entry, and a warning.
            if apis.len().saturating_add(api_errors.len()) >= catalog_api::MAX_INTERFACES {
                api_errors.push("more than 16 kind: API documents".to_owned());
                continue;
            }
            match crate::interfaces::api(&doc) {
                Ok(a) => apis.push(a),
                Err(field) => api_errors.push(format!(
                    "kind: API #{}: invalid {field}",
                    apis.len()
                        .saturating_add(api_errors.len())
                        .saturating_add(1)
                )),
            }
        } else {
            ignored = ignored.saturating_add(1);
        }
    }
    api_errors.dedup();
    let Some(doc) = component else {
        return Ok(Parsed {
            owner: None,
            descriptor: None,
            ignored,
            hints: Hints::default(),
        });
    };
    let doc: Doc =
        serde_json::from_value(doc).map_err(|_| DescriptorError::Invalid("Component shape"))?;
    let title = bounded(
        doc.metadata
            .title
            .clone()
            .or_else(|| doc.metadata.name.clone()),
        MAX_TITLE,
        "metadata.name",
    )?
    .unwrap_or_default();
    if doc.metadata.tags.len() > MAX_TAGS
        || doc
            .metadata
            .tags
            .iter()
            .any(|t| t.chars().count() > MAX_WORD)
    {
        return Err(DescriptorError::Invalid("metadata.tags"));
    }
    if doc.metadata.links.len() > MAX_LINKS {
        return Err(DescriptorError::Invalid("metadata.links"));
    }
    let mut links = Vec::new();
    for l in doc.metadata.links {
        // T9: a non-https link is dropped, not refused.
        if l.url.len() <= MAX_URL && safe_link(&l.url).is_some() {
            links.push(Link {
                url: l.url,
                title: bounded(l.title, MAX_TITLE, "metadata.links.title")?,
            });
        }
    }
    let mut hints = Hints {
        apis,
        api_errors,
        ..hints(&doc.metadata.annotations)
    };
    relations(&doc.spec, &mut hints);
    let owner = bounded(doc.spec.owner, MAX_TITLE, "spec.owner")?;
    let name = doc.metadata.name.clone().filter(|n| backstage_word(n));
    Ok(Parsed {
        hints,
        owner,
        descriptor: Some(Descriptor {
            title,
            name,
            description: bounded(doc.metadata.description, MAX_TEXT, "metadata.description")?,
            type_: bounded(doc.spec.type_, MAX_WORD, "spec.type")?,
            lifecycle: bounded(doc.spec.lifecycle, MAX_WORD, "spec.lifecycle")?,
            system: bounded(doc.spec.system, MAX_TITLE, "spec.system")?,
            tags: doc.metadata.tags,
            links,
        }),
        ignored,
    })
}

fn first_line(s: &str) -> String {
    s.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

/// `spec.owner` names `team`: `weebo`, `group:weebo` and
/// `group:default/weebo` are the same (Backstage, RFC 0007 §4.2). No alias.
pub fn names_team(owner: &str, team: &str) -> bool {
    let owner = owner.trim();
    let bare = owner
        .strip_prefix("group:")
        .map_or(owner, |rest| rest.strip_prefix("default/").unwrap_or(rest));
    !team.is_empty() && bare == team
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four real descriptors of RFC 0007 [R12], owner moved to `weebo`.
    const DEV_CLI: &str = include_str!("../tests/fixtures/dev-cli.catalog-info.yaml");
    const WEEBO4: &str = include_str!("../tests/fixtures/weebo4.catalog-info.yaml");

    #[test]
    fn the_real_descriptors_parse() {
        let p = parse(DEV_CLI.as_bytes()).unwrap();
        assert_eq!(p.owner.as_deref(), Some("weebo"));
        let d = p.descriptor.unwrap();
        assert_eq!(d.title, "DevCli");
        assert_eq!(d.type_.as_deref(), Some("service"));
        assert_eq!(d.system.as_deref(), Some("infra"));
        assert_eq!(d.tags.len(), 4);
        assert_eq!(d.links.len(), 2);
        // RFC 0008 §6.P.4: the annotation read since 2025 [R2].
        assert_eq!(p.hints.eol, [("rust".to_owned(), "1.84".to_owned())]);
        let p = parse(WEEBO4.as_bytes()).unwrap();
        assert_eq!(p.descriptor.unwrap().links.len(), 6);
        // This repository's own (RFC 0014 §6.P.0): its three relations kept.
        let p = parse(include_bytes!("../../../catalog-info.yaml")).unwrap();
        assert_eq!(p.owner.as_deref(), Some("weebo"));
        assert_eq!(
            (p.hints.relations.len(), p.hints.relations_declared),
            (3, 3)
        );
    }

    /// RFC 0007 §4.2: the two annotations name other locations; anything
    /// that is not a forge id and a slug is dropped (T8), 8 at most.
    #[test]
    fn annotations_name_locations_and_nothing_else() {
        let yaml = "kind: Component\nmetadata:\n  name: a\n  annotations:\n    github.com/project-slug: batleforc/WeeboDevImage\n    catalog.weebo.io/locations: 'gitlab:batleforc/weebo, forgejo:../x, GitLab:a/b, gitlab:a/b?x, x, forgejo:batleforc-org/WeeboDevImage'\n    other: {nested: 1}\nspec: {owner: weebo}\n";
        let h = parse(yaml.as_bytes()).unwrap().hints;
        assert_eq!(h.github.unwrap().to_string(), "batleforc/WeeboDevImage");
        let got: Vec<String> = h
            .locations
            .iter()
            .map(|l| format!("{}:{}", l.forge, l.slug))
            .collect();
        assert_eq!(
            got,
            [
                "gitlab:batleforc/weebo",
                "forgejo:batleforc-org/WeeboDevImage"
            ]
        );
        let many = format!(
            "kind: Component\nmetadata:\n  annotations:\n    catalog.weebo.io/locations: '{}'\n",
            vec!["gitlab:a/b"; 20].join(",")
        );
        assert_eq!(
            parse(many.as_bytes()).unwrap().hints.locations.len(),
            MAX_HINTS
        );
        let bad = "kind: Component\nmetadata:\n  annotations:\n    github.com/project-slug: https://evil/x\n";
        assert_eq!(parse(bad.as_bytes()).unwrap().hints, Hints::default());
    }

    #[test]
    fn owner_forms_are_equivalent_and_nothing_else_is() {
        for ok in ["weebo", "group:weebo", "group:default/weebo", " weebo "] {
            assert!(names_team(ok, "weebo"), "{ok}");
        }
        for no in [
            "WeeboDev",
            "Weebo",
            "user:weebo",
            "group:other/weebo",
            "mobile",
            "",
        ] {
            assert!(!names_team(no, "weebo"), "{no}");
        }
        assert!(!names_team("", ""));
    }

    #[test]
    fn only_the_first_component_is_read_the_rest_counted() {
        let yaml = "kind: System\nmetadata: {name: s}\n---\nkind: Component\nmetadata: {name: a}\nspec: {owner: weebo}\n---\nkind: Component\nmetadata: {name: b}\nspec: {owner: mobile}\n";
        let p = parse(yaml.as_bytes()).unwrap();
        assert_eq!(p.owner.as_deref(), Some("weebo"));
        assert_eq!(p.ignored, 2);
        let none = parse(b"kind: API\nmetadata: {name: x}\n").unwrap();
        assert_eq!((none.owner, none.descriptor), (None, None));
    }

    /// T9: a hostile link is dropped; text is kept as text.
    #[test]
    fn non_https_links_are_dropped() {
        let yaml = "kind: Component\nmetadata:\n  name: '<script>x</script>'\n  links:\n  - url: 'javascript:alert(1)'\n  - url: https://ok.example\nspec: {owner: weebo}\n";
        let d = parse(yaml.as_bytes()).unwrap().descriptor.unwrap();
        assert_eq!(d.links.len(), 1);
        assert_eq!(d.title, "<script>x</script>");
    }

    /// T7: aliases, 65 KiB, 17 documents and deep nesting are bounded errors.
    #[test]
    fn hostile_yaml_is_a_bounded_error() {
        let alias = "a: &x [1, 2]\nb: *x\nkind: Component\n";
        assert!(matches!(
            parse(alias.as_bytes()),
            Err(DescriptorError::Yaml(_))
        ));
        let bomb = "a: &a [x, x]\nb: &b [*a, *a]\nc: &c [*b, *b]\nd: [*c, *c]\n";
        assert!(parse(bomb.as_bytes()).is_err());
        let big = format!(
            "kind: Component\nmetadata:\n  description: '{}'\n",
            "x".repeat(65 * 1024)
        );
        assert_eq!(parse(big.as_bytes()), Err(DescriptorError::TooLarge));
        let many = "kind: API\n---\n".repeat(17);
        assert!(parse(many.as_bytes()).is_err());
        let sixteen = "kind: API\n---\n".repeat(15) + "kind: API\n";
        assert!(parse(sixteen.as_bytes()).is_ok());
        let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
        assert!(parse(deep.as_bytes()).is_err());
        assert!(parse(&[0xff, 0xfe]).is_err());
    }

    /// RFC 0014 §4.2: kinds and teams by default, `default` is the
    /// declaring team, a resource has none, kinds compare without case.
    #[test]
    fn references_take_their_defaults() {
        let r = |raw, k| entity_ref(raw, k);
        assert_eq!(
            r("weebodevimage", RelationKind::Component),
            Some((RelationKind::Component, None, "weebodevimage".to_owned()))
        );
        assert_eq!(
            r("Component:default/DevCli", RelationKind::Api),
            Some((RelationKind::Component, None, "DevCli".to_owned()))
        );
        assert_eq!(
            r("api:mobile/app-api", RelationKind::Component),
            Some((
                RelationKind::Api,
                Some("mobile".to_owned()),
                "app-api".to_owned()
            ))
        );
        assert_eq!(
            r("resource:infra/forgejo", RelationKind::Component),
            Some((RelationKind::Resource, None, "forgejo".to_owned()))
        );
        for bad in [
            "",
            "system:x",
            "group:weebo",
            "Component:Foo!",
            "a/b/c",
            "a b",
            ":x",
            "x/",
            "<script>",
            &"x".repeat(64),
        ] {
            assert_eq!(r(bad, RelationKind::Component), None, "{bad}");
        }
    }

    /// RFC 0014 §4.3, T6: a malformed key or element is dropped and said,
    /// never refused; 32 kept, the count said.
    #[test]
    fn relations_are_bounded_and_never_refuse_the_descriptor() {
        let yaml = "kind: Component\nmetadata: {name: weebo-si}\nspec:\n  owner: weebo\n  dependsOn: [component:weebodevimage, resource:forgejo, 'Component:Foo!', 3]\n  consumesApis: portal-api\n  providesApis: null\n";
        let p = parse(yaml.as_bytes()).unwrap();
        assert_eq!(p.descriptor.unwrap().name.as_deref(), Some("weebo-si"));
        let got: Vec<(RelationType, RelationKind, &str)> = p
            .hints
            .relations
            .iter()
            .map(|r| (r.type_, r.kind, r.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (
                    RelationType::DependsOn,
                    RelationKind::Component,
                    "weebodevimage"
                ),
                (RelationType::DependsOn, RelationKind::Resource, "forgejo"),
            ]
        );
        assert_eq!(
            p.hints.relation_errors,
            [
                "dependsOn[2] \"Component:Foo!\" is not a valid reference: dropped",
                "dependsOn[3] \"3\" is not a valid reference: dropped",
                "consumesApis is not a list: ignored",
                "providesApis is not a list: ignored",
            ]
        );
        let many = format!(
            "kind: Component\nspec:\n  dependsOn: [{}]\n  providesApis: [a, b]\n",
            (0..40)
                .map(|i| format!("c{i}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        let h = parse(many.as_bytes()).unwrap().hints;
        assert_eq!((h.relations.len(), h.relations_declared), (32, 42));
        // A name that is not a Backstage word is no name, not a refusal.
        let odd = "kind: Component\nmetadata: {name: 'Dev Cli'}\n";
        let d = parse(odd.as_bytes()).unwrap().descriptor.unwrap();
        assert_eq!((d.name, d.title.as_str()), (None, "Dev Cli"));
    }

    #[test]
    fn over_long_fields_are_invalid_not_truncated() {
        let yaml = format!(
            "kind: Component\nmetadata:\n  name: '{}'\n",
            "x".repeat(254)
        );
        assert_eq!(
            parse(yaml.as_bytes()),
            Err(DescriptorError::Invalid("metadata.name"))
        );
        let tags = format!(
            "kind: Component\nmetadata:\n  tags: [{}]\n",
            vec!["t"; 33].join(",")
        );
        assert!(parse(tags.as_bytes()).is_err());
        let shape = "kind: Component\nmetadata: {tags: {a: 1}}\n";
        assert_eq!(
            parse(shape.as_bytes()),
            Err(DescriptorError::Invalid("Component shape"))
        );
    }
}
