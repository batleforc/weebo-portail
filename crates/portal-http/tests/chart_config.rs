//! The portal's TOML as the chart renders it parses (RFC 0009 §4.1, §4.3):
//! the dashboard off by default, on with `portal.dashboard.enabled`, and a
//! value §4.3 refuses is refused at start, not silently served.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test"
)]

use portal_http::config::parse;
use portal_http::dashboard::Dashboard;
use testkit::chart::render;

fn portal_toml(sets: &[&str]) -> String {
    let objects = render(sets).unwrap();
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
