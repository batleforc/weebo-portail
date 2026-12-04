//! The portal's TOML as the chart renders it parses (RFC 0009 §4.1, §4.3):
//! the dashboard off by default, on with `portal.dashboard.enabled`, and a
//! value §4.3 refuses is refused at start, not silently served. Same for
//! `[features.daily]`: absent by default, its ConfigMap mounted when given.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

use portal_http::config::parse;
use portal_http::dashboard::Dashboard;
use testkit::chart::{render, render_with};

fn portal_toml(sets: &[&str]) -> String {
    let objects = render(sets).unwrap();
    portal_toml_of(&objects)
}

fn portal_toml_of(objects: &[kube::api::DynamicObject]) -> String {
    let cm = objects
        .iter()
        .find(|o| {
            o.types.as_ref().is_some_and(|t| t.kind == "ConfigMap")
                && o.metadata.name.as_deref() == Some("portal-config")
        })
        .unwrap();
    cm.data
        .pointer("/data/config.toml")
        .and_then(serde_json::Value::as_str)
        .unwrap()
        .to_owned()
}

#[test]
fn the_rendered_dashboard_is_off_by_default_and_parses_when_on() {
    let off = parse(&portal_toml(&[])).unwrap();
    assert!(
        Dashboard::from_config(off.features.dashboard.as_ref())
            .unwrap()
            .is_none()
    );
    let on = parse(&portal_toml(&["portal.dashboard.enabled=true"])).unwrap();
    let dash = Dashboard::from_config(on.features.dashboard.as_ref())
        .unwrap()
        .unwrap();
    assert_eq!(dash.che_url(), "https://cde.dev.weebo.poc");
    assert_eq!(
        dash.namespace_for(Some("max")).as_deref(),
        Some("dev-ws-max")
    );
    for bad in [
        "portal.dashboard.cheUrl=http://cde.dev.weebo.poc",
        "portal.dashboard.workspaceNamespace=dev-ws-all",
        "portal.dashboard.logTailLines=0",
    ] {
        assert!(parse(&portal_toml(&[bad])).is_err(), "{bad}");
    }
}

#[test]
fn the_rendered_daily_is_absent_by_default_and_mounts_its_configmap() {
    assert!(parse(&portal_toml(&[])).unwrap().features.daily.is_none());
    let sets = [
        "portal.daily.message=Bonjour \"tout le monde\"",
        "portal.daily.messageBy=Max",
        "portal.daily.memesConfigMap=daily-memes",
        "portal.daily.memes[0].file=chat.png",
        "portal.daily.memes[0].alt=Un chat",
        "portal.daily.memes[0].by=team weebo",
    ];
    let objects = render(&sets).unwrap();
    let daily = parse(&portal_toml_of(&objects))
        .unwrap()
        .features
        .daily
        .unwrap();
    assert_eq!(daily.message.as_deref(), Some("Bonjour \"tout le monde\""));
    assert_eq!(daily.message_by.as_deref(), Some("Max"));
    let dir = daily.memes_dir.unwrap();
    assert_eq!(daily.memes[0].by.as_deref(), Some("team weebo"));
    let pod = &objects
        .iter()
        .find(|o| {
            o.types.as_ref().is_some_and(|t| t.kind == "Deployment")
                && o.metadata.name.as_deref() == Some("portal")
        })
        .unwrap()
        .data["spec"]["template"]["spec"];
    let mount = pod["containers"][0]["volumeMounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "daily-memes")
        .unwrap();
    assert_eq!(mount["mountPath"].as_str(), dir.to_str());
    assert_eq!(mount["readOnly"], true);
    assert!(
        pod["volumes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["configMap"]["name"] == "daily-memes")
    );
    // A meme without its ConfigMap, or a bad name, is refused at start.
    for bad in [
        &[
            "portal.daily.memes[0].file=chat.png",
            "portal.daily.memes[0].alt=Un chat",
        ][..],
        &[
            "portal.daily.memesConfigMap=daily-memes",
            "portal.daily.memes[0].file=../etc.png",
            "portal.daily.memes[0].alt=x",
        ],
    ] {
        assert!(parse(&portal_toml(bad)).is_err(), "{bad:?}");
    }
}

/// RFC 0010 §4.1, §13: phase 2 off by default (no OAuth2 key, no mount);
/// on, the two file paths and the Secret mounted optionally, read-only,
/// its two keys only (the portal reads no Secret through the API).
#[test]
fn phase_two_mounts_the_oauth2_secret_optionally_and_parses() {
    let on = ["selfService.enabled=true"];
    let off = parse(&portal_toml(&on))
        .unwrap()
        .features
        .self_service
        .unwrap();
    assert!(!off.open_pull_requests && off.oauth_client_id_file.is_none());
    let objects = render(&[on[0], "selfService.openPullRequests=true"]).unwrap();
    let ss = parse(&portal_toml_of(&objects))
        .unwrap()
        .features
        .self_service
        .unwrap();
    assert!(ss.open_pull_requests);
    let id = ss.oauth_client_id_file.unwrap();
    let pod = &objects
        .iter()
        .find(|o| {
            o.types.as_ref().is_some_and(|t| t.kind == "Deployment")
                && o.metadata.name.as_deref() == Some("portal")
        })
        .unwrap()
        .data["spec"]["template"]["spec"];
    let mount = pod["containers"][0]["volumeMounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "forgejo-oauth")
        .unwrap();
    assert_eq!(mount["readOnly"], true);
    assert!(id.starts_with(mount["mountPath"].as_str().unwrap()));
    let volume = pod["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "forgejo-oauth")
        .unwrap();
    assert_eq!(volume["secret"]["secretName"], "portal-forgejo-oauth");
    assert_eq!(volume["secret"]["optional"], true);
    assert_eq!(volume["secret"]["items"].as_array().unwrap().len(), 2);
}

/// RFC 0012 §4.1, §4.3: no path by default; the values' path reaches the
/// portal's TOML whole (dotted and bracketed keys kept), and a path §4.3
/// refuses stops the start.
#[test]
fn the_rendered_paths_parse_and_a_text_field_is_refused() {
    let none = parse(&portal_toml(&["selfService.enabled=true"])).unwrap();
    assert!(none.features.self_service.unwrap().paths.is_empty());
    let files = ["tests/values-paths.yaml"];
    let toml = portal_toml_of(&render_with(&files, &[]).unwrap());
    let ss = parse(&toml).unwrap().features.self_service.unwrap();
    let path = &ss.paths[0];
    assert_eq!((path.id.as_str(), path.steps.len()), ("nouveau-projet", 2));
    assert_eq!(
        path.steps[1].values["spec.locations[0].slug"],
        "{team}/{name}"
    );
    assert!(path.fields[0].required);
    let bad = render_with(&files, &["selfService.paths[0].fields[0].type=text"]).unwrap();
    assert!(parse(&portal_toml_of(&bad)).is_err());
}

/// RFC 0020 §4.1: an enabled plugin reaches the portal as `enabled` only,
/// and the portal knows it from its registry.
#[test]
fn the_rendered_plugins_reach_the_portal() {
    let on = parse(&portal_toml(&["plugins.runbook.enabled=true"])).unwrap();
    let plugins = portal_http::routes::panels::enabled_plugins(&on.plugins).unwrap();
    assert_eq!(plugins[0].id, "runbook");
    assert!(parse(&portal_toml(&[])).unwrap().plugins.is_empty());
}

/// RFC 0020 §6.7: the organization offer (`server_set`, no `behavior`)
/// turns `forgejo-org` on in the portal, whose rule sets `spec.ownerRef`.
#[test]
fn an_owner_offer_turns_forgejo_org_on() {
    let files = ["tests/values-forges.yaml"];
    let config = parse(&portal_toml_of(&render_with(&files, &[]).unwrap())).unwrap();
    let rules = portal_http::routes::self_service::offer_rules(&config.plugins).unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].key, "forgejo-org.owner");
    assert_eq!(rules[0].kind, "ForgejoOrganization");
}
