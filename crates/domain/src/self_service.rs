//! Self-service (RFC 0010 phase 1), pure: the checks of §4.3 an offer must
//! pass (the operator at start, the portal on every offer it reads), the
//! typed fields of the form, the object built from them in types and
//! serialised by serde (never a concatenation, threat T4), the Kubernetes
//! dialect of a CRD schema converted for `jsonschema`, the errors mapped to
//! the fields, whether an offer is open for a team (`AppProject`, CRD,
//! `*NamespacePolicy` through the kit's `evaluate`), and the
//! `branch-protection` check.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::self_service::{FieldType, MAX_FIELDS, OfferField, SelfServiceOfferSpec, reason};
use catalog_api::{Check, CheckValue};
use serde_json::{Map, Value};
use weebo_kit_domain::allow_list::{Decision, Effect, Request, Rule, evaluate_policies};

use crate::build::{CheckProvider, Tab};

/// Longest value of a field, in bytes (RFC 0010 §4.3).
pub const MAX_VALUE: usize = 256;
/// Paths a field may never write: they can give power (threat T3).
const FORBIDDEN: [&str; 3] = ["spec.ownerRef", "spec.instanceRef", "spec.sharedWith"];
/// Highest list index a path may hold (`spec.locations[0]`).
const MAX_INDEX: usize = 7;

/// One step of a field path: a key, and an index when it is a list.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    key: String,
    index: Option<usize>,
}

/// `metadata.name`, `spec.locations[0].slug`: keys `[A-Za-z][A-Za-z0-9]*`
/// of 63 characters at most, an optional `[0-7]`. `None` otherwise.
fn steps(path: &str) -> Option<Vec<Step>> {
    if path.len() > 128 {
        return None;
    }
    path.split('.')
        .map(|part| {
            let (key, index) = match part.strip_suffix(']') {
                Some(rest) => {
                    let (key, n) = rest.split_once('[')?;
                    let n: usize = n.parse().ok().filter(|n| *n <= MAX_INDEX)?;
                    (key, Some(n))
                }
                None => (part, None),
            };
            let ok = key.len() <= 63
                && key.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && key.chars().all(|c| c.is_ascii_alphanumeric());
            ok.then(|| Step {
                key: key.to_owned(),
                index,
            })
        })
        .collect()
}

/// `path` is a field path an offer may hold: `metadata.name` or under
/// `spec.` (RFC 0012: what a path's step may set).
pub(crate) fn path_ok(path: &str) -> bool {
    steps(path).is_some() && (path == "metadata.name" || path.starts_with("spec."))
}

/// `path` equals `prefix` or lies under it (`spec.ownerRef.name`).
fn under(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

/// The JSON pointer of a field path (`/spec/locations/0/slug`).
fn pointer(path: &str) -> String {
    steps(path)
        .unwrap_or_default()
        .iter()
        .map(|s| match s.index {
            Some(i) => format!("/{}/{i}", s.key),
            None => format!("/{}", s.key),
        })
        .collect()
}

/// `[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?`.
pub fn dns_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// The checks of RFC 0010 §4.3 on one offer: allow-list of paths, closed
/// file template, closed `names`. `Err` names the first broken rule.
pub fn check_offer(o: &SelfServiceOfferSpec) -> Result<(), String> {
    let id_ok = (1..=40).contains(&o.id.len())
        && o.id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !id_ok {
        return Err(format!("id {:?} is not [a-z0-9-]{{1,40}}", o.id));
    }
    if o.fields.is_empty() || o.fields.len() > MAX_FIELDS {
        return Err(format!("offer {}: 1 to {MAX_FIELDS} fields", o.id));
    }
    let file_ok = o.file.contains("{name}")
        && o.file.len() <= 128
        && !o.file.starts_with('.')
        && o.file.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'{' | b'}' | b'.' | b'_' | b'-')
        })
        && !o.file.replace("{name}", "").contains(['{', '}']);
    if !file_ok {
        return Err(format!(
            "offer {}: file must hold {{name}}, no '/', only [a-z0-9{{}}._-]",
            o.id
        ));
    }
    if let Some(b) = &o.behavior {
        let ok = b
            .split_once('.')
            .is_some_and(|(p, r)| dns_label(p) && p.len() <= 30 && dns_label(r));
        if !ok {
            return Err(format!(
                "offer {}: behavior {b:?} is not <plugin>.<rule>",
                o.id
            ));
        }
    }
    for s in &o.server_set {
        if !under(s, "spec") || s == "spec" || steps(s).is_none() {
            return Err(format!(
                "offer {}: server_set {s:?} is not under spec.",
                o.id
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for f in &o.fields {
        let p = f.path.as_str();
        if steps(p).is_none() || !(p == "metadata.name" || p.starts_with("spec.")) {
            return Err(format!(
                "offer {}: field {p:?} is neither metadata.name nor under spec.",
                o.id
            ));
        }
        if let Some(bad) = FORBIDDEN
            .iter()
            .copied()
            .chain(o.server_set.iter().map(String::as_str))
            .find(|bad| under(p, bad) || under(bad, p))
        {
            return Err(format!("offer {}: field {p:?} touches {bad}", o.id));
        }
        if !seen.insert(p) {
            return Err(format!("offer {}: field {p:?} twice", o.id));
        }
        if f.names
            .iter()
            .any(|n| n.as_str() != "{team}" && n.as_str() != "{team}-*")
        {
            return Err(format!(
                "offer {}: names of {p:?} must be exactly {{team}} or {{team}}-*",
                o.id
            ));
        }
        if f.type_ == FieldType::Enum && f.values.is_empty() {
            return Err(format!("offer {}: enum {p:?} without values", o.id));
        }
        if let Some(d) = &f.default
            && let Err(e) = typed(f, d)
        {
            return Err(format!("offer {}: default of {p:?}: {e}", o.id));
        }
    }
    for f in &o.fields {
        if let Some(s) = &f.same_as
            && (!seen.contains(s.as_str()) || s == &f.path)
        {
            return Err(format!(
                "offer {}: same_as {s:?} is not another field",
                o.id
            ));
        }
    }
    match o.fields.iter().find(|f| f.path == "metadata.name") {
        Some(f) if f.type_ == FieldType::DnsLabel && f.required && f.same_as.is_none() => Ok(()),
        _ => Err(format!(
            "offer {}: needs a required dns-label field metadata.name (the file name)",
            o.id
        )),
    }
}

/// [`check_offer`] on each, and no `id` twice: `(id, error)` of the
/// refused ones.
pub fn check_offers(offers: &[SelfServiceOfferSpec]) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    offers
        .iter()
        .filter_map(|o| {
            let r = if seen.insert(o.id.as_str()) {
                check_offer(o)
            } else {
                Err(format!("offer {}: id twice", o.id))
            };
            r.err().map(|e| (o.id.clone(), e))
        })
        .collect()
}

/// A value refused before the schema (RFC 0010 §4.3, `invalid_field`) or
/// by it (`schema`): the field it belongs to, a French sentence, and the
/// validator's own words (shown in `lang="en"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldError {
    /// A field path; `None`: the object as a whole (shown at the bottom
    /// with `at`).
    pub field: Option<String>,
    /// The JSON pointer the schema complained at, when it is no field's.
    pub at: Option<String>,
    pub message: String,
    pub raw: Option<String>,
}

impl FieldError {
    pub(crate) fn field(f: &OfferField, message: String) -> Self {
        Self {
            field: Some(f.path.clone()),
            at: None,
            message,
            raw: None,
        }
    }
}

/// One value checked by its type: the JSON it becomes.
pub(crate) fn typed(f: &OfferField, v: &str) -> Result<Value, String> {
    if v.len() > MAX_VALUE {
        return Err(format!("{} : {MAX_VALUE} octets au plus.", f.label));
    }
    match f.type_ {
        FieldType::DnsLabel if dns_label(v) => Ok(Value::from(v)),
        FieldType::DnsLabel => Err(format!(
            "{} : minuscules, chiffres et « - », 63 caractères au plus, ni début ni fin par « - ».",
            f.label
        )),
        // The general shape only: the CRD's own pattern is the schema's.
        FieldType::Slug
            if !v.is_empty()
                && v.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-')
                }) =>
        {
            Ok(Value::from(v))
        }
        FieldType::Slug => Err(format!(
            "{} : lettres, chiffres, « / », « . », « _ » et « - » seulement.",
            f.label
        )),
        FieldType::Enum if f.values.iter().any(|x| x == v) => Ok(Value::from(v)),
        FieldType::Enum => Err(format!(
            "{} : une valeur parmi {}.",
            f.label,
            f.values.join(", ")
        )),
        FieldType::Int => match v.parse::<i64>() {
            Ok(n) if f.min.is_none_or(|m| n >= m) && f.max.is_none_or(|m| n <= m) => {
                Ok(Value::from(n))
            }
            _ => Err(format!(
                "{} : un entier{}{}.",
                f.label,
                f.min
                    .map(|m| format!(" d'au moins {m}"))
                    .unwrap_or_default(),
                f.max.map(|m| format!(" d'au plus {m}")).unwrap_or_default()
            )),
        },
        FieldType::Bool => match v {
            "true" => Ok(Value::from(true)),
            "false" => Ok(Value::from(false)),
            _ => Err(format!("{} : true ou false.", f.label)),
        },
        FieldType::Text if !v.chars().any(char::is_control) => Ok(Value::from(v)),
        FieldType::Text => Err(format!("{} : aucun caractère de contrôle.", f.label)),
    }
}

/// `names` resolved for `team`: `{team}` is the team's own name, `{team}-*`
/// a name that starts with `<team>-` and goes on.
pub(crate) fn named(f: &OfferField, team: &str, v: &str) -> Result<(), String> {
    if f.names.is_empty() {
        return Ok(());
    }
    let prefix = format!("{team}-");
    let ok = f.names.iter().any(|n| match n.as_str() {
        "{team}" => v == team,
        _ => v.len() > prefix.len() && v.starts_with(&prefix),
    });
    if ok {
        Ok(())
    } else if !f.names.iter().any(|n| n == "{team}") {
        Err(format!("{} : le nom doit commencer par {prefix}", f.label))
    } else if f.names.len() == 1 {
        Err(format!("{} : le nom doit être {team}.", f.label))
    } else {
        Err(format!(
            "{} : {team}, ou un nom qui commence par {prefix}",
            f.label
        ))
    }
}

/// Puts `value` at `path` in `root`, making the objects and lists on the
/// way (a list is padded with empty objects up to its index).
fn put(root: &mut Map<String, Value>, path: &str, value: Value) {
    let Some(all) = steps(path) else { return };
    let mut node = root;
    let mut iter = all.iter().peekable();
    while let Some(step) = iter.next() {
        let last = iter.peek().is_none();
        match step.index {
            None if last => {
                node.insert(step.key.clone(), value);
                return;
            }
            None => {
                let next = node
                    .entry(step.key.clone())
                    .or_insert_with(|| Value::Object(Map::new()));
                if !next.is_object() {
                    *next = Value::Object(Map::new());
                }
                let Value::Object(m) = next else { return };
                node = m;
            }
            Some(i) => {
                let list = node
                    .entry(step.key.clone())
                    .or_insert_with(|| Value::Array(Vec::new()));
                if !list.is_array() {
                    *list = Value::Array(Vec::new());
                }
                let Value::Array(items) = list else { return };
                while items.len() <= i {
                    items.push(Value::Object(Map::new()));
                }
                let Some(slot) = items.get_mut(i) else { return };
                if last {
                    *slot = value;
                    return;
                }
                if !slot.is_object() {
                    *slot = Value::Object(Map::new());
                }
                let Value::Object(m) = slot else { return };
                node = m;
            }
        }
    }
}

/// The object an offer makes for `team` from the form's `values` (field
/// path → text), typed field by field; `metadata.namespace` is
/// `team-<team>` whatever was sent (RFC 0010 §4.2). Returns the object
/// and its `metadata.name`, or every refused field.
pub fn build_object(
    o: &SelfServiceOfferSpec,
    team: &str,
    values: &BTreeMap<String, String>,
) -> Result<(Value, String), Vec<FieldError>> {
    let mut errors = Vec::new();
    let mut root = Map::new();
    root.insert("apiVersion".into(), Value::from(o.kind.api_version()));
    root.insert("kind".into(), Value::from(o.kind.kind.clone()));
    let mut name = String::new();
    for f in &o.fields {
        let sent = match &f.same_as {
            Some(other) => values.get(other).map(|v| v.to_lowercase()),
            None => values.get(&f.path).cloned(),
        };
        let v = sent
            .filter(|v| !v.trim().is_empty())
            .or_else(|| f.default.clone());
        let Some(v) = v else {
            if f.required {
                errors.push(FieldError::field(f, format!("{} : champ requis.", f.label)));
            }
            continue;
        };
        match typed(f, &v).and_then(|j| named(f, team, &v).map(|()| j)) {
            Ok(j) => {
                if f.path == "metadata.name" {
                    name.clone_from(&v);
                }
                put(&mut root, &f.path, j);
            }
            Err(m) => errors.push(FieldError::field(f, m)),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    put(
        &mut root,
        "metadata.namespace",
        Value::from(format!("team-{team}")),
    );
    Ok((Value::Object(root), name))
}

/// The only `server_set` path the portal knows how to set (RFC 0010 §4.2):
/// the developer's `ForgejoUser` of the team.
pub const OWNER_REF: &str = "spec.ownerRef";

/// RFC 0020 §6.7: the rule of an offer, `<plugin>.<rule>`; an offer with
/// a `server_set` and no `behavior` is the deprecated alias of
/// `forgejo-org.owner` when it is that offer (RFC 0010 decision 11).
/// `None`: no rule (then `server_set` must be empty).
pub fn behavior_of(o: &SelfServiceOfferSpec) -> Option<&str> {
    if let Some(b) = &o.behavior {
        return Some(b);
    }
    let alias = o.server_set == [OWNER_REF]
        && o.kind.group == "forgejo.weebo.io"
        && o.kind.kind == "ForgejoOrganization";
    alias.then_some("forgejo-org.owner")
}

/// Sets a `server_set` path of a built object: the server's value, never
/// a form's.
pub fn set_server(object: &mut Value, path: &str, value: Value) {
    if let Value::Object(root) = object {
        put(root, path, value);
    }
}

/// The file at the root of the team repository (RFC 0010 §4.2): the
/// template with `{name}`, a DNS label already checked.
pub fn file_name(o: &SelfServiceOfferSpec, name: &str) -> String {
    o.file.replace("{name}", name)
}

/// The YAML of the object, written by serde (threat T4).
pub fn to_yaml(object: &Value) -> Result<String, String> {
    serde_saphyr::to_string(object).map_err(|e| e.to_string())
}

/// What the apiserver checks and `jsonschema` does not (RFC 0010 §4.2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotChecked {
    /// `x-kubernetes-validations` (CEL rules).
    pub cel: bool,
    /// `format` keywords, annotations only in draft 2020-12.
    pub format: bool,
}

/// The Kubernetes dialect of an `openAPIV3Schema` turned into JSON Schema
/// (RFC 0010 §4.2): `nullable` adds `null` to the type,
/// `x-kubernetes-int-or-string` is an integer or a string, and an object
/// with `properties` refuses others unless it preserves unknown fields
/// (the apiserver would prune them silently).
pub fn convert(schema: &Value) -> (Value, NotChecked) {
    let mut out = schema.clone();
    // What the apiserver adds to every object's schema.
    if let Some(Value::Object(props)) = out.get_mut("properties") {
        for (key, s) in [
            ("apiVersion", serde_json::json!({ "type": "string" })),
            ("kind", serde_json::json!({ "type": "string" })),
            ("metadata", serde_json::json!({ "type": "object" })),
        ] {
            props.entry(key).or_insert(s);
        }
    }
    let mut nc = NotChecked::default();
    convert_node(&mut out, &mut nc);
    (out, nc)
}

fn convert_node(node: &mut Value, nc: &mut NotChecked) {
    let Value::Object(m) = node else { return };
    if m.remove("x-kubernetes-validations").is_some() {
        nc.cel = true;
    }
    if m.contains_key("format") {
        nc.format = true;
    }
    if m.remove("x-kubernetes-int-or-string") == Some(Value::Bool(true)) {
        m.insert("type".into(), serde_json::json!(["integer", "string"]));
    }
    if m.remove("nullable") == Some(Value::Bool(true))
        && let Some(Value::String(t)) = m.get("type").cloned()
    {
        m.insert("type".into(), serde_json::json!([t, "null"]));
    }
    let preserve = m.remove("x-kubernetes-preserve-unknown-fields") == Some(Value::Bool(true));
    if m.contains_key("properties") && !preserve && !m.contains_key("additionalProperties") {
        m.insert("additionalProperties".into(), Value::Bool(false));
    }
    for key in ["properties", "patternProperties"] {
        if let Some(Value::Object(props)) = m.get_mut(key) {
            props.values_mut().for_each(|v| convert_node(v, nc));
        }
    }
    for key in ["items", "additionalProperties", "not"] {
        if let Some(v) = m.get_mut(key) {
            convert_node(v, nc);
        }
    }
    for key in ["allOf", "anyOf", "oneOf"] {
        if let Some(Value::Array(list)) = m.get_mut(key) {
            list.iter_mut().for_each(|v| convert_node(v, nc));
        }
    }
}

/// A compiled validator of a converted schema (cached by the portal, by
/// `crdVersion`).
pub struct Compiled {
    validator: jsonschema::Validator,
    pub not_checked: NotChecked,
}

/// Compiles the CRD schema (converted first). No remote `$ref` is ever
/// fetched: the crate has no resolver feature (RFC 0010 §7.3).
pub fn compile(schema: &Value) -> Result<Compiled, String> {
    let (converted, not_checked) = convert(schema);
    jsonschema::validator_for(&converted)
        .map(|validator| Compiled {
            validator,
            not_checked,
        })
        .map_err(|e| e.to_string())
}

/// The schema's errors on `object`, each under the field its pointer
/// belongs to, in French for the common kinds (pattern, enum, required,
/// length), the validator's words beside it. 16 at most.
pub fn schema_errors(c: &Compiled, o: &SelfServiceOfferSpec, object: &Value) -> Vec<FieldError> {
    use jsonschema::error::ValidationErrorKind as K;
    c.validator
        .iter_errors(object)
        .take(16)
        .map(|e| {
            let mut at = e.instance_path().as_str().to_owned();
            if let K::Required { property } = e.kind() {
                at = format!("{at}/{}", property.as_str().unwrap_or_default());
            }
            let field = o.fields.iter().find(|f| {
                let p = pointer(&f.path);
                at == p || at.starts_with(&format!("{p}/"))
            });
            let label = field.map_or("La valeur", |f| f.label.as_str());
            let message = match e.kind() {
                K::Pattern { .. } if field.is_some_and(|f| f.type_ == FieldType::Slug) => {
                    format!("{label} doit s'écrire propriétaire/nom.")
                }
                K::Pattern { .. } => format!("{label} ne respecte pas le motif attendu."),
                K::Enum { .. } => format!("{label} : valeur hors de la liste permise."),
                K::Required { .. } => format!("{label} : champ requis par le type."),
                K::MinLength { .. } | K::MaxLength { .. } => {
                    format!("{label} : longueur hors des bornes du type.")
                }
                K::AdditionalProperties { .. } => "Champ inconnu du type.".to_owned(),
                _ => format!("{label} : refusé par le schéma du type."),
            };
            FieldError {
                field: field.map(|f| f.path.clone()),
                at: field.is_none().then_some(at),
                message,
                raw: Some(e.to_string().chars().take(512).collect()),
            }
        })
        .collect()
}

/// An `AppProject`'s rule on namespaced kinds (Argo CD's
/// `IsGroupKindPermitted`): an empty whitelist permits every kind; a
/// blacklisted one never is. `*` matches anything; other globs are names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppProjectView {
    pub name: String,
    pub whitelist: Vec<(String, String)>,
    pub blacklist: Vec<(String, String)>,
}

fn group_kinds(spec: Option<&Value>, key: &str) -> Vec<(String, String)> {
    spec.and_then(|s| s.get(key))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(256)
        .filter_map(|e| {
            Some((
                e.get("group")?.as_str()?.to_owned(),
                e.get("kind")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

impl AppProjectView {
    /// From an `AppProject` object.
    pub fn from_object(name: String, data: &Value) -> Self {
        let spec = data.get("spec");
        Self {
            name,
            whitelist: group_kinds(spec, "namespaceResourceWhitelist"),
            blacklist: group_kinds(spec, "namespaceResourceBlacklist"),
        }
    }

    pub fn permits(&self, group: &str, kind: &str) -> bool {
        let hit = |(g, k): &(String, String)| (g == "*" || g == group) && (k == "*" || k == kind);
        (self.whitelist.is_empty() || self.whitelist.iter().any(hit))
            && !self.blacklist.iter().any(hit)
    }
}

/// The rules of `*NamespacePolicy` objects in the kit's shape: one list per
/// policy; every `allowed<Dimension>` list but `allowedKinds` scopes it.
pub fn policy_rules(policies: &[Value]) -> Vec<Vec<Rule<String>>> {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    policies
        .iter()
        .map(|p| {
            p.pointer("/spec/rules")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_object)
                .map(|r| Rule {
                    namespaces: r.get("namespaces").map(strings).unwrap_or_default(),
                    kinds: r.get("allowedKinds").map(strings).unwrap_or_default(),
                    scopes: r
                        .iter()
                        .filter(|(k, v)| {
                            k.starts_with("allowed") && *k != "allowedKinds" && v.is_array()
                        })
                        .map(|(k, v)| (k.clone(), strings(v)))
                        .collect(),
                    effect: match r.get("effect").and_then(Value::as_str) {
                        Some("Deny") => Effect::Deny,
                        _ => Effect::Allow,
                    },
                })
                .collect()
        })
        .collect()
}

/// What was read for one offer this pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read<T> {
    Found(T),
    /// The CRD (of the kind, or of the policy) is not installed.
    Missing,
    /// Any other error: never « no policy, so allowed » (RFC 0010 §4.2).
    Unknown,
}

/// Whether an offer of `group`/`kind` is open for `team`, and why
/// (RFC 0010 §4.2): its `AppProject` `team-<team>` lets the kind through,
/// the CRD is installed, the policies allow `team-<team>` with empty
/// references. `projects`: `None` when the list failed.
pub fn team_state(
    team: &str,
    group: &str,
    kind: &str,
    projects: Option<&[AppProjectView]>,
    crd: &Read<()>,
    policy: &Read<(String, Vec<Vec<Rule<String>>>)>,
) -> (bool, &'static str) {
    let Some(projects) = projects else {
        return (false, reason::UNKNOWN);
    };
    let namespace = format!("team-{team}");
    if !projects
        .iter()
        .find(|p| p.name == namespace)
        .is_some_and(|p| p.permits(group, kind))
    {
        return (false, reason::NOT_IN_APP_PROJECT);
    }
    match crd {
        Read::Found(()) => {}
        Read::Missing => return (false, reason::CRD_MISSING),
        Read::Unknown => return (false, reason::UNKNOWN),
    }
    match policy {
        Read::Missing => (true, reason::OPEN),
        Read::Unknown => (false, reason::UNKNOWN),
        Read::Found((policy_kind, rules)) => {
            let request = Request {
                namespace: namespace.as_str(),
                kind: kind.to_owned(),
                references: BTreeMap::new(),
            };
            match evaluate_policies(policy_kind, &request, rules) {
                Decision::Allowed => (true, reason::OPEN),
                Decision::Denied(_) => (false, reason::DENIED_BY_POLICY),
            }
        }
    }
}

/// `branch-protection` (RFC 0010 §4.2, Code tab): the forge's `protected`
/// of the default branch of the first confirmed location; `None`: no
/// answer.
pub struct BranchProtection;

pub const BRANCH_PROTECTION: &str = "branch-protection";

impl CheckProvider for BranchProtection {
    type Facts = Option<bool>;

    fn tab(&self) -> Tab {
        Tab::Code
    }

    fn checks(&self, protected: &Option<bool>) -> Vec<Check> {
        let (value, reason, message) = match protected {
            Some(false) => (
                CheckValue::Todo,
                "Unprotected",
                "the default branch is not protected",
            ),
            Some(true) => (
                CheckValue::Ok,
                "Protected",
                "the default branch is protected",
            ),
            None => (
                CheckValue::Unknown,
                "NoAnswer",
                "the forge did not say whether the default branch is protected",
            ),
        };
        vec![Check {
            name: BRANCH_PROTECTION.to_owned(),
            value,
            reason: reason.to_owned(),
            message: message.to_owned(),
        }]
    }
}

#[cfg(test)]
mod tests;
