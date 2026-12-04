use serde_json::json;

use super::*;

/// The `component` offer of RFC 0010 §4.1.
pub(crate) fn component() -> SelfServiceOfferSpec {
    serde_json::from_value(json!({
        "id": "component",
        "title": "Déclarer un projet",
        "kind": { "group": "catalog.weebo.io", "version": "v1alpha1", "kind": "Component" },
        "file": "selfservice-component-{name}.yaml",
        "fields": [
            { "path": "metadata.name", "label": "Nom", "type": "dns-label", "required": true },
            { "path": "spec.locations[0].forge", "label": "Forge", "type": "enum",
              "values": ["forgejo", "github", "gitlab"], "default": "forgejo" },
            { "path": "spec.locations[0].slug", "label": "Dépôt", "type": "slug", "required": true },
            { "path": "spec.visibility", "label": "Visibilité", "type": "enum",
              "values": ["Team", "Public"], "default": "Team" }
        ]
    }))
    .unwrap()
}

/// One way to break an offer.
type Break = Box<dyn Fn(&mut SelfServiceOfferSpec)>;

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// The Component CRD as crdgen writes it.
fn component_schema() -> Value {
    let crd: Value =
        serde_json::from_str(include_str!("../../../../deploy/crd/component.yaml")).unwrap();
    crd.pointer("/spec/versions/0/schema/openAPIV3Schema")
        .unwrap()
        .clone()
}

#[test]
fn the_documented_offer_passes_section_4_3() {
    assert_eq!(check_offer(&component()), Ok(()));
}

/// Threat T3 and §4.3: one refusal per row, each named.
#[test]
fn section_4_3_refuses_each_row() {
    let cases: Vec<(&str, Break)> = vec![
        ("no fields", Box::new(|o| o.fields.clear())),
        ("id", Box::new(|o| o.id = "Component".into())),
        ("id length", Box::new(|o| o.id = "a".repeat(41))),
        ("file without name", Box::new(|o| o.file = "x.yaml".into())),
        ("file slash", Box::new(|o| o.file = "a/{name}.yaml".into())),
        (
            "file charset",
            Box::new(|o| o.file = "A-{name}.yaml".into()),
        ),
        (
            "file other var",
            Box::new(|o| o.file = "{team}-{name}.yaml".into()),
        ),
        ("file hidden", Box::new(|o| o.file = ".{name}.yaml".into())),
        (
            "status path",
            Box::new(|o| o.fields[1].path = "status.x".into()),
        ),
        (
            "namespace",
            Box::new(|o| o.fields[1].path = "metadata.namespace".into()),
        ),
        (
            "ownerRef",
            Box::new(|o| o.fields[1].path = "spec.ownerRef.name".into()),
        ),
        (
            "instanceRef",
            Box::new(|o| o.fields[1].path = "spec.instanceRef".into()),
        ),
        (
            "sharedWith",
            Box::new(|o| o.fields[1].path = "spec.sharedWith[0]".into()),
        ),
        (
            "spec itself",
            Box::new(|o| o.fields[1].path = "spec".into()),
        ),
        (
            "server_set",
            Box::new(|o| o.server_set = vec!["spec.locations".into()]),
        ),
        (
            "behavior",
            Box::new(|o| o.behavior = Some("forgejo-org".into())),
        ),
        (
            "names star",
            Box::new(|o| o.fields[0].names = vec!["*".into()]),
        ),
        (
            "names glued",
            Box::new(|o| o.fields[0].names = vec!["{team}*".into()]),
        ),
        (
            "twice",
            Box::new(|o| o.fields[2].path = "spec.locations[0].forge".into()),
        ),
        (
            "bad path",
            Box::new(|o| o.fields[2].path = "spec.a b".into()),
        ),
        (
            "index",
            Box::new(|o| o.fields[2].path = "spec.locations[9].slug".into()),
        ),
        ("enum empty", Box::new(|o| o.fields[3].values.clear())),
        (
            "default off",
            Box::new(|o| o.fields[3].default = Some("Secret".into())),
        ),
        (
            "no name",
            Box::new(|o| {
                o.fields.remove(0);
            }),
        ),
        ("optional name", Box::new(|o| o.fields[0].required = false)),
        (
            "same_as nowhere",
            Box::new(|o| o.fields[3].same_as = Some("spec.x".into())),
        ),
    ];
    for (what, break_it) in cases {
        let mut o = component();
        break_it(&mut o);
        assert!(check_offer(&o).is_err(), "{what}");
    }
    let refused = check_offers(&[component(), component()]);
    assert_eq!(refused.len(), 1, "the second id");
}

#[test]
fn a_value_is_typed_before_anything() {
    let o = component();
    let err = build_object(&o, "weebo", &values(&[("spec.locations[0].slug", "a/b")])).unwrap_err();
    assert_eq!(err[0].field.as_deref(), Some("metadata.name"));
    assert!(err[0].message.contains("requis"));
    for bad in ["Weebo", "-a", "a_b", &"a".repeat(64)] {
        let v = values(&[("metadata.name", bad), ("spec.locations[0].slug", "a/b")]);
        assert!(build_object(&o, "weebo", &v).is_err(), "{bad}");
    }
    let long = "a/".to_owned() + &"b".repeat(300);
    let v = values(&[("metadata.name", "x"), ("spec.locations[0].slug", &long)]);
    assert!(
        build_object(&o, "weebo", &v).unwrap_err()[0]
            .message
            .contains("256")
    );
    let v = values(&[
        ("metadata.name", "x"),
        ("spec.locations[0].slug", "a/b"),
        ("spec.visibility", "Secret"),
    ]);
    assert_eq!(
        build_object(&o, "weebo", &v).unwrap_err()[0]
            .field
            .as_deref(),
        Some("spec.visibility")
    );
}

/// Threat T4: a hostile value stays a string in typed YAML; the namespace
/// is the team's whatever was sent.
#[test]
fn the_object_is_typed_and_its_namespace_forced() {
    let mut o = component();
    o.fields.push(OfferField {
        path: "spec.description".into(),
        label: "Description".into(),
        type_: FieldType::Text,
        required: false,
        values: vec![],
        default: None,
        min: None,
        max: None,
        names: vec![],
        same_as: None,
    });
    let hostile = "x\nmetadata:\n  namespace: kube-system # {{ }} ]";
    let v = values(&[
        ("metadata.name", "weebo-image"),
        ("spec.locations[0].slug", "batleforc-org/WeeboDevImage"),
        ("spec.description", "a: b # c"),
        ("metadata.namespace", "kube-system"),
    ]);
    let (obj, name) = build_object(&o, "weebo", &v).unwrap();
    assert_eq!(name, "weebo-image");
    assert_eq!(obj["metadata"]["namespace"], "team-weebo");
    assert_eq!(obj["spec"]["locations"][0]["forge"], "forgejo");
    assert_eq!(obj["spec"]["visibility"], "Team");
    let yaml = to_yaml(&obj).unwrap();
    let back: Value = serde_saphyr::from_str(&yaml).unwrap();
    assert_eq!(back, obj, "{yaml}");
    // A control character is refused, a newline included.
    let v = values(&[
        ("metadata.name", "x"),
        ("spec.locations[0].slug", "a/b"),
        ("spec.description", hostile),
    ]);
    assert!(build_object(&o, "weebo", &v).is_err());
    assert_eq!(
        file_name(&o, "weebo-image"),
        "selfservice-component-weebo-image.yaml"
    );
}

#[test]
fn names_follow_the_chosen_team() {
    let mut o = component();
    o.fields[0].names = vec!["{team}-*".into()];
    let ok = |n: &str| {
        build_object(
            &o,
            "portail",
            &values(&[("metadata.name", n), ("spec.locations[0].slug", "a/b")]),
        )
    };
    assert!(ok("portail-devhub").is_ok());
    for bad in ["devhub", "portail", "portailmobile"] {
        let e = ok(bad).unwrap_err();
        assert!(e[0].message.contains("commencer par portail-"), "{bad}");
    }
    assert!(ok("portail-").is_err(), "not a DNS label");
}

/// RFC 0011 §4.3: a boolean is `true` or `false`, rendered as one; and a
/// field bounded by `{team}` and `{team}-*` says both forms when refused.
#[test]
fn bools_are_booleans_and_the_team_itself_can_be_allowed() {
    let mut o = component();
    o.fields.push(OfferField {
        path: "spec.private".into(),
        label: "Privé".into(),
        type_: FieldType::Bool,
        required: false,
        values: vec![],
        default: Some("true".into()),
        min: None,
        max: None,
        names: vec![],
        same_as: None,
    });
    assert_eq!(check_offer(&o), Ok(()));
    o.fields[0].names = vec!["{team}".into(), "{team}-*".into()];
    let ask = |name: &str, private: Option<&str>| {
        let mut v = vec![("metadata.name", name), ("spec.locations[0].slug", "a/b")];
        v.extend(private.map(|p| ("spec.private", p)));
        build_object(&o, "weebo", &values(&v))
    };
    // The default applies, and stays a boolean in the YAML.
    let (obj, _) = ask("weebo", None).unwrap();
    assert_eq!(obj["spec"]["private"], json!(true));
    assert!(to_yaml(&obj).unwrap().contains("private: true"));
    assert_eq!(
        ask("weebo-api", Some("false")).unwrap().0["spec"]["private"],
        json!(false)
    );
    assert!(ask("weebo", Some("oui")).is_err());
    let e = ask("mobile", None).unwrap_err();
    assert_eq!(
        e[0].message,
        "Nom : weebo, ou un nom qui commence par weebo-"
    );
    // A default that is not a boolean makes the offer invalid.
    o.fields[4].default = Some("oui".into());
    assert!(check_offer(&o).is_err());
}

#[test]
fn ints_are_bounded_and_same_as_copies_lowercase() {
    let f = OfferField {
        path: "spec.replicas".into(),
        label: "Répliques".into(),
        type_: FieldType::Int,
        required: true,
        values: vec![],
        default: None,
        min: Some(1),
        max: Some(3),
        names: vec![],
        same_as: None,
    };
    assert_eq!(typed(&f, "2"), Ok(json!(2)));
    assert!(typed(&f, "4").is_err() && typed(&f, "x").is_err() && typed(&f, "0").is_err());
    let mut o = component();
    o.fields.push(OfferField {
        path: "spec.name".into(),
        label: "Nom".into(),
        type_: FieldType::DnsLabel,
        same_as: Some("metadata.name".into()),
        ..f
    });
    assert_eq!(check_offer(&o), Ok(()));
}

#[test]
fn the_kubernetes_dialect_is_converted() {
    let raw = json!({
        "type": "object",
        "x-kubernetes-validations": [{ "rule": "true" }],
        "properties": {
            "a": { "type": "string", "nullable": true, "format": "date-time" },
            "b": { "x-kubernetes-int-or-string": true },
            "free": { "type": "object", "x-kubernetes-preserve-unknown-fields": true,
                      "properties": { "x": { "type": "string" } } },
            "list": { "type": "array", "items": { "type": "object",
                      "properties": { "y": { "type": "string" } } } }
        }
    });
    let (s, nc) = convert(&raw);
    assert!(nc.cel && nc.format);
    assert_eq!(s["properties"]["a"]["type"], json!(["string", "null"]));
    assert_eq!(s["properties"]["b"]["type"], json!(["integer", "string"]));
    assert_eq!(s["additionalProperties"], json!(false));
    assert!(
        s["properties"]["free"]
            .get("additionalProperties")
            .is_none()
    );
    assert_eq!(
        s["properties"]["list"]["items"]["additionalProperties"],
        json!(false)
    );
    let c = compile(&raw).unwrap();
    let good = json!({ "a": null, "b": 3, "free": { "z": 1 } });
    let errs: Vec<String> = c
        .validator
        .iter_errors(&good)
        .map(|e| e.to_string())
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    assert!(!c.validator.is_valid(&json!({ "c": 1 })));
}

/// §6.P.4: `pas-un-slug` passes the form's type, the CRD's pattern refuses
/// it, under « Dépôt », with the raw message beside it.
#[test]
fn the_schema_refuses_under_the_field() {
    let o = component();
    let c = compile(&component_schema()).unwrap();
    assert!(c.not_checked.cel, "the Component CRD has CEL rules");
    let v = values(&[
        ("metadata.name", "weebo-image"),
        ("spec.locations[0].slug", "pas-un-slug"),
    ]);
    let (obj, _) = build_object(&o, "weebo", &v).unwrap();
    let errors = schema_errors(&c, &o, &obj);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].field.as_deref(), Some("spec.locations[0].slug"));
    assert_eq!(errors[0].message, "Dépôt doit s'écrire propriétaire/nom.");
    assert!(errors[0].raw.as_deref().unwrap().contains("does not match"));
    let v = values(&[
        ("metadata.name", "weebo-image"),
        ("spec.locations[0].slug", "batleforc-org/WeeboDevImage"),
    ]);
    let (obj, _) = build_object(&o, "weebo", &v).unwrap();
    assert!(schema_errors(&c, &o, &obj).is_empty());
    // A path no field owns goes to the bottom, with its pointer.
    let mut extra = obj.clone();
    extra["spec"]["unknown"] = json!(1);
    let e = schema_errors(&c, &o, &extra);
    assert_eq!(
        (e[0].field.clone(), e[0].at.as_deref()),
        (None, Some("/spec"))
    );
}

fn project(whitelist: &[(&str, &str)]) -> AppProjectView {
    AppProjectView::from_object(
        "team-weebo".into(),
        &json!({ "spec": { "namespaceResourceWhitelist":
            whitelist.iter().map(|(g, k)| json!({ "group": g, "kind": k })).collect::<Vec<_>>() } }),
    )
}

/// Threat T1: open only when the AppProject, the CRD and the policies all
/// agree; an unreadable policy is `Unknown`, never « allowed ».
#[test]
fn an_offer_is_open_only_when_everything_agrees() {
    let g = "forgejo.weebo.io";
    let k = "ForgejoOrganization";
    let ok = [project(&[("catalog.weebo.io", "Component"), (g, k)])];
    let none = Read::Missing;
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Found(()), &none),
        (true, reason::OPEN)
    );
    assert_eq!(
        team_state("weebo", g, k, None, &Read::Found(()), &none).1,
        reason::UNKNOWN
    );
    let other = [project(&[("catalog.weebo.io", "Component")])];
    assert_eq!(
        team_state("weebo", g, k, Some(&other), &Read::Found(()), &none).1,
        reason::NOT_IN_APP_PROJECT
    );
    assert_eq!(
        team_state("mobile", g, k, Some(&ok), &Read::Found(()), &none).1,
        reason::NOT_IN_APP_PROJECT,
        "no AppProject team-mobile"
    );
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Missing, &none).1,
        reason::CRD_MISSING
    );
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Unknown, &none).1,
        reason::UNKNOWN
    );
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Found(()), &Read::Unknown).1,
        reason::UNKNOWN
    );
    let policies = |rules: Value| {
        Read::Found((
            "ForgejoNamespacePolicy".to_owned(),
            policy_rules(&[json!({ "spec": { "rules": rules } })]),
        ))
    };
    let allow = policies(json!([{ "namespaces": ["team-*"], "allowedKinds": [k],
                                   "allowedOrganizations": ["weebo-*"] }]));
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Found(()), &allow),
        (true, reason::OPEN)
    );
    let deny = policies(json!([
        { "namespaces": ["team-*"], "allowedKinds": [k] },
        { "namespaces": ["team-weebo"], "allowedKinds": [k], "effect": "Deny" }
    ]));
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Found(()), &deny).1,
        reason::DENIED_BY_POLICY
    );
    // A policy that exists with nothing for this namespace: default deny.
    let empty = policies(json!([]));
    assert_eq!(
        team_state("weebo", g, k, Some(&ok), &Read::Found(()), &empty).1,
        reason::DENIED_BY_POLICY
    );
}

#[test]
fn an_app_project_follows_argo_cd() {
    assert!(
        project(&[]).permits("x", "Y"),
        "empty whitelist: every namespaced kind"
    );
    assert!(project(&[("*", "*")]).permits("x", "Y"));
    assert!(!project(&[("catalog.weebo.io", "Component")]).permits("catalog.weebo.io", "Resource"));
    let mut p = project(&[]);
    p.blacklist = vec![("catalog.weebo.io".into(), "*".into())];
    assert!(!p.permits("catalog.weebo.io", "Component"));
}

/// §6.P.9: unprotected → « à faire », protected → « bon », no answer →
/// « inconnu »; written in the Component (Code tab).
#[test]
fn branch_protection_has_three_answers() {
    let value = |p| BranchProtection.checks(&p)[0].clone();
    assert_eq!(
        (value(Some(false)).value, value(Some(false)).reason.as_str()),
        (CheckValue::Todo, "Unprotected")
    );
    assert_eq!(value(Some(true)).value, CheckValue::Ok);
    assert_eq!(
        (value(None).value, value(None).reason.as_str()),
        (CheckValue::Unknown, "NoAnswer")
    );
    assert_eq!(BranchProtection.tab(), Tab::Code);
}

/// RFC 0020 §6.7: an offer names its rule; the organization offer without
/// one is the alias of `forgejo-org.owner`, nothing else is.
#[test]
fn the_rule_of_an_offer_or_its_alias() {
    let mut o = component();
    assert_eq!(behavior_of(&o), None);
    o.server_set = vec![OWNER_REF.into()];
    assert_eq!(behavior_of(&o), None);
    o.kind.group = "forgejo.weebo.io".into();
    o.kind.kind = "ForgejoOrganization".into();
    assert_eq!(behavior_of(&o), Some("forgejo-org.owner"));
    o.behavior = Some("other.rule".into());
    assert_eq!(behavior_of(&o), Some("other.rule"));
}
