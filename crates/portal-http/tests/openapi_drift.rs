//! The committed `ui/openapi.json` is the spec the code produces: an API
//! change without `task recu` fails here, not in the browser.

#[test]
fn committed_spec_matches_the_code() {
    let committed = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ui/openapi.json"
    ))
    .expect("ui/openapi.json exists (task recu)");
    let committed: serde_json::Value = serde_json::from_str(&committed).unwrap();
    let generated = serde_json::to_value(portal_http::openapi_spec()).unwrap();
    assert_eq!(
        committed, generated,
        "ui/openapi.json is stale: run `task recu`"
    );
}
