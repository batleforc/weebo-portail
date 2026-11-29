//! RFC 0009 T3, alone in its test binary (tracing caches what each call
//! site wants across threads, see `logs.rs`): after a clone check whose log
//! holds a credential and the whole clone output, the portal's logs say a
//! check was asked, and hold nothing of the log.

mod common;

use std::sync::Arc;

use common::{Logs, Seen, TestClients, dashboard, json, log_apiserver, portal_with, secret};
use testkit::oidc::FakeIssuer;

#[tokio::test]
async fn t3_nothing_of_the_log_is_logged() {
    let logs = Logs::default();
    let _guard = logs.capture();
    let seen: Seen = Arc::default();
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), log_apiserver(seen));
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;
    for name in ["cloned", "refused", "huge"] {
        let res = portal
            .get(
                &format!("/api/v1/me/workspaces/{name}/clone-check"),
                Some(&max),
            )
            .await;
        assert_eq!(res.status(), 200, "{name}");
        json(res).await;
    }

    let text = logs.text();
    assert!(text.contains("clone check requested"), "{text}");
    for leaked in [
        secret().as_str(),
        "***@",
        "No space left",
        "project-clone-2213940861",
        "<script>",
        "yyyy",
    ] {
        assert!(!text.contains(leaked), "{leaked} in the logs: {text}");
    }
}
