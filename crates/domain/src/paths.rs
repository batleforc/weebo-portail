//! Paths (RFC 0012), pure: a path is a list of existing offers filled by
//! one form. It only pre-fills: each step's values go through the offer's
//! own render, unchanged. Here: the checks of §4.3 made at start, and the
//! substitution of `{team}` and `{field}` into each step's values, from
//! fields typed first (threat T2: no `text`, no `slug`).

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::self_service::{FieldType, OfferField};
use serde::Deserialize;

use crate::self_service::{FieldError, MAX_VALUE, dns_label, named, path_ok, typed};

/// Bounds of §4.1.
pub const MAX_PATHS: usize = 8;
const MAX_STEPS: usize = 4;
const MAX_FIELDS: usize = 8;
const MAX_LINKS: usize = 4;

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PathSpec {
    /// A DNS label of 40 characters at most.
    pub id: String,
    pub title: String,
    pub fields: Vec<PathField>,
    pub steps: Vec<PathStep>,
    /// Shown once the pull request is open.
    #[serde(default)]
    pub links: Vec<PathLink>,
}

/// One field of a path's form: an [`OfferField`] without `path` nor
/// `same_as`, of type `dns-label`, `enum`, `int` or `bool` only.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PathField {
    /// `[a-z][a-z0-9]*`, 32 at most, never `team`: the `{id}` of a template.
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub type_: FieldType,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub names: Vec<String>,
}

impl PathField {
    /// The same field as an offer's, to share `typed` and `named`.
    pub fn as_offer(&self) -> OfferField {
        OfferField {
            path: self.id.clone(),
            label: self.label.clone(),
            type_: self.type_,
            required: self.required,
            values: self.values.clone(),
            default: self.default.clone(),
            min: None,
            max: None,
            names: self.names.clone(),
            same_as: None,
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PathStep {
    /// The id of a `SelfServiceOffer`.
    pub offer: String,
    /// The offer's field path → a template with `{team}` and `{field}`.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PathLink {
    pub label: String,
    /// `https://<fixed host>/…`, a template after the host.
    pub url: String,
}

/// The `{keys}` of a template; `None`: a brace that does not close.
fn placeholders(template: &str) -> Option<Vec<&str>> {
    let mut keys = Vec::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        let (key, tail) = after.split_once('}')?;
        if before.contains('}') || key.contains('{') {
            return None;
        }
        keys.push(key);
        rest = tail;
    }
    (!rest.contains('}')).then_some(keys)
}

/// `template` with each `{key}` replaced once, in one pass: a value is
/// never read again as a template. `None`: a key has no value.
fn fill(template: &str, vars: &BTreeMap<&str, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        let (key, tail) = after.split_once('}')?;
        out.push_str(before);
        out.push_str(vars.get(key)?);
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}

/// The checks of RFC 0012 §4.3 on one path. `Err` names the first broken
/// rule.
pub fn check_path(p: &PathSpec) -> Result<(), String> {
    let id = &p.id;
    if !dns_label(id) || id.len() > 40 {
        return Err(format!("path id {id:?} is not a DNS label of 40 at most"));
    }
    let label_ok = |l: &str| !l.trim().is_empty() && l.chars().count() <= 64;
    if !label_ok(&p.title) {
        return Err(format!("path {id}: title of 1 to 64 characters"));
    }
    if p.fields.is_empty() || p.fields.len() > MAX_FIELDS {
        return Err(format!("path {id}: 1 to {MAX_FIELDS} fields"));
    }
    if p.steps.is_empty() || p.steps.len() > MAX_STEPS {
        return Err(format!("path {id}: 1 to {MAX_STEPS} steps"));
    }
    if p.links.len() > MAX_LINKS {
        return Err(format!("path {id}: {MAX_LINKS} links at most"));
    }
    let mut known = BTreeSet::from(["team"]);
    for f in &p.fields {
        let name = f.id.as_str();
        let name_ok = name.len() <= 32
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if !name_ok || !known.insert(name) {
            return Err(format!(
                "path {id}: field {name:?} is not [a-z][a-z0-9]*, is `team`, or comes twice"
            ));
        }
        if !label_ok(&f.label) {
            return Err(format!("path {id}: field {name}: label of 1 to 64"));
        }
        // T2: a substituted value never holds a `/` or a space.
        if matches!(f.type_, FieldType::Text | FieldType::Slug) {
            return Err(format!(
                "path {id}: field {name}: only dns-label, enum, int and bool"
            ));
        }
        if f.names.iter().any(|n| n != "{team}" && n != "{team}-*") {
            return Err(format!(
                "path {id}: names of {name} must be {{team}} or {{team}}-*"
            ));
        }
        if f.type_ == FieldType::Enum && f.values.is_empty() {
            return Err(format!("path {id}: enum {name} without values"));
        }
        if let Some(d) = &f.default
            && let Err(e) = typed(&f.as_offer(), d)
        {
            return Err(format!("path {id}: default of {name}: {e}"));
        }
    }
    let all_known = |template: &str| {
        placeholders(template).is_some_and(|keys| keys.iter().all(|k| known.contains(k)))
    };
    let mut offers = BTreeSet::new();
    for s in &p.steps {
        if !dns_label(&s.offer) || !offers.insert(s.offer.as_str()) {
            return Err(format!(
                "path {id}: step offer {:?} is not an offer id, or comes twice",
                s.offer
            ));
        }
        for (path, template) in &s.values {
            if !path_ok(path) || template.len() > MAX_VALUE || !all_known(template) {
                return Err(format!(
                    "path {id}: step {}: {path:?} is not a field path, or its value names an unknown {{field}}",
                    s.offer
                ));
            }
        }
    }
    for l in &p.links {
        let rest = l.url.strip_prefix("https://").unwrap_or_default();
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        // T5: the host is fixed, whatever the form sends.
        let ok = label_ok(&l.label)
            && !host.is_empty()
            && !host.contains(['{', '}', '@'])
            && l.url.len() <= 512
            && !l.url.contains(char::is_whitespace)
            && all_known(&l.url);
        if !ok {
            return Err(format!(
                "path {id}: link {:?} must be https:// with a fixed host and known {{fields}}",
                l.label
            ));
        }
    }
    Ok(())
}

/// [`check_path`] on each, [`MAX_PATHS`] at most, no `id` twice.
pub fn check_paths(paths: &[PathSpec]) -> Result<(), String> {
    if paths.len() > MAX_PATHS {
        return Err(format!("{MAX_PATHS} paths at most"));
    }
    let mut seen = BTreeSet::new();
    for p in paths {
        if !seen.insert(p.id.as_str()) {
            return Err(format!("path {}: id twice", p.id));
        }
        check_path(p)?;
    }
    Ok(())
}

/// What a path asks for one team: each step's values for its offer, in
/// order, and the links (`label`, `url`).
#[derive(Debug, PartialEq, Eq)]
pub struct Filled {
    pub steps: Vec<BTreeMap<String, String>>,
    pub links: Vec<(String, String)>,
}

/// The form's `sent` values (field id → text), typed field by field like
/// an offer's, then put into each step's templates. A template that names
/// an optional field left empty is dropped: the offer's default applies.
pub fn step_values(
    p: &PathSpec,
    team: &str,
    sent: &BTreeMap<String, String>,
) -> Result<Filled, Vec<FieldError>> {
    let mut vars = BTreeMap::from([("team", team.to_owned())]);
    let mut errors = Vec::new();
    for f in &p.fields {
        let of = f.as_offer();
        let v = sent
            .get(&f.id)
            .filter(|v| !v.trim().is_empty())
            .cloned()
            .or_else(|| f.default.clone());
        let Some(v) = v else {
            if f.required {
                errors.push(FieldError::field(
                    &of,
                    format!("{} : champ requis.", f.label),
                ));
            }
            continue;
        };
        match typed(&of, &v).and_then(|_| named(&of, team, &v)) {
            Ok(()) => {
                vars.insert(f.id.as_str(), v);
            }
            Err(m) => errors.push(FieldError::field(&of, m)),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Filled {
        steps: p
            .steps
            .iter()
            .map(|s| {
                s.values
                    .iter()
                    .filter_map(|(path, t)| fill(t, &vars).map(|v| (path.clone(), v)))
                    .collect()
            })
            .collect(),
        links: p
            .links
            .iter()
            .filter_map(|l| fill(&l.url, &vars).map(|u| (l.label.clone(), u)))
            .collect(),
    })
}

/// The path's field that feeds `offer_path` in `step`: where an error of
/// that offer field is shown.
pub fn fed_by(step: &PathStep, offer_path: &str) -> Option<String> {
    placeholders(step.values.get(offer_path)?)?
        .into_iter()
        .find(|k| *k != "team")
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = r#"
id = "nouveau-projet"
title = "Nouveau projet"
fields = [{ id = "name", label = "Nom", type = "dns-label", required = true }]
links = [{ label = "Ouvrir dans Che", url = "https://cde.dev.weebo.poc/#https://git.weebo.poc/{team}/{name}" }]

[[steps]]
offer = "forgejo-repository"
[steps.values]
"metadata.name" = "{name}"
"spec.organizationRef.remoteName" = "{team}"

[[steps]]
offer = "component"
[steps.values]
"metadata.name" = "{name}"
"spec.locations[0].slug" = "{team}/{name}"
"#;

    fn path(edit: impl FnOnce(&mut PathSpec)) -> PathSpec {
        let mut p: PathSpec = toml::from_str(PATH).unwrap();
        edit(&mut p);
        p
    }

    type Edit = Box<dyn FnOnce(&mut PathSpec)>;

    fn sent(name: &str) -> BTreeMap<String, String> {
        BTreeMap::from([("name".to_owned(), name.to_owned())])
    }

    #[test]
    fn the_shipped_shape_passes_and_fills_each_step() {
        let p = path(|_| {});
        check_path(&p).unwrap();
        let f = step_values(&p, "weebo", &sent("essai")).unwrap();
        assert_eq!(f.steps[0]["spec.organizationRef.remoteName"], "weebo");
        assert_eq!(f.steps[1]["spec.locations[0].slug"], "weebo/essai");
        assert_eq!(
            f.links,
            [(
                "Ouvrir dans Che".to_owned(),
                "https://cde.dev.weebo.poc/#https://git.weebo.poc/weebo/essai".to_owned()
            )]
        );
        assert_eq!(
            fed_by(&p.steps[1], "spec.locations[0].slug").as_deref(),
            Some("name")
        );
        assert_eq!(fed_by(&p.steps[0], "spec.organizationRef.remoteName"), None);
    }

    /// §4.3, each refusal; T2 (text, slug) and T5 (links).
    #[test]
    fn check_path_refuses_what_section_4_3_lists() {
        let cases: Vec<(&str, Edit)> = vec![
            (
                "unknown {x}",
                Box::new(|p| {
                    p.steps[0]
                        .values
                        .insert("spec.name".into(), "{nope}".into());
                }),
            ),
            (
                "open brace",
                Box::new(|p| {
                    p.steps[0].values.insert("spec.name".into(), "{name".into());
                }),
            ),
            (
                "text field",
                Box::new(|p| p.fields[0].type_ = FieldType::Text),
            ),
            (
                "slug field",
                Box::new(|p| p.fields[0].type_ = FieldType::Slug),
            ),
            (
                "field named team",
                Box::new(|p| p.fields[0].id = "team".into()),
            ),
            (
                "http link",
                Box::new(|p| p.links[0].url = "http://cde.dev.weebo.poc/{name}".into()),
            ),
            (
                "templated host",
                Box::new(|p| p.links[0].url = "https://{name}.example/".into()),
            ),
            (
                "userinfo host",
                Box::new(|p| p.links[0].url = "https://a@evil.example/{name}".into()),
            ),
            (
                "same offer twice",
                Box::new(|p| p.steps[1].offer = "forgejo-repository".into()),
            ),
            (
                "five steps",
                Box::new(|p| {
                    for i in 0..3 {
                        let mut s = p.steps[0].clone();
                        s.offer = format!("o{i}");
                        p.steps.push(s);
                    }
                }),
            ),
            (
                "nine fields",
                Box::new(|p| {
                    for i in 0..8 {
                        let mut f = p.fields[0].clone();
                        f.id = format!("f{i}");
                        p.fields.push(f);
                    }
                }),
            ),
            ("no step", Box::new(|p| p.steps.clear())),
            ("bad id", Box::new(|p| p.id = "Nouveau".into())),
            (
                "not a field path",
                Box::new(|p| {
                    p.steps[0].values.insert("spec..x".into(), "a".into());
                }),
            ),
        ];
        for (what, edit) in cases {
            assert!(check_path(&path(edit)).is_err(), "{what}");
        }
        let twice = [path(|_| {}), path(|_| {})];
        assert!(check_paths(&twice).is_err(), "id twice");
        assert!(check_paths(&twice[..1]).is_ok());
    }

    #[test]
    fn fields_are_typed_before_any_substitution() {
        let p = path(|_| {});
        for bad in ["a/b", "A", "a b", "", "-a"] {
            let e = step_values(&p, "weebo", &sent(bad)).unwrap_err();
            assert_eq!(e[0].field.as_deref(), Some("name"), "{bad}");
        }
        // A value is never read again as a template.
        let p = path(|p| {
            p.fields[0].type_ = FieldType::Enum;
            p.fields[0].values = vec!["{team}".into()];
        });
        let f = step_values(&p, "weebo", &sent("{team}")).unwrap();
        assert_eq!(f.steps[1]["spec.locations[0].slug"], "weebo/{team}");
    }

    #[test]
    fn an_optional_field_left_empty_drops_its_templates() {
        let p = path(|p| {
            p.fields.push(PathField {
                id: "vis".into(),
                label: "Visibilité".into(),
                type_: FieldType::Enum,
                required: false,
                values: vec!["Team".into(), "Public".into()],
                default: None,
                names: Vec::new(),
            });
            p.steps[1]
                .values
                .insert("spec.visibility".into(), "{vis}".into());
        });
        check_path(&p).unwrap();
        let f = step_values(&p, "weebo", &sent("essai")).unwrap();
        assert!(!f.steps[1].contains_key("spec.visibility"));
        let mut with = sent("essai");
        with.insert("vis".into(), "Public".into());
        let f = step_values(&p, "weebo", &with).unwrap();
        assert_eq!(f.steps[1]["spec.visibility"], "Public");
    }
}
