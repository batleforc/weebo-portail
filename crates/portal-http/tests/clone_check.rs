//! RFC 0009 phase 4, « Vérifier le clone », without a cluster: the viewer's
//! client is an apiserver that records every request and answers pods and
//! logs (envtest has no kubelet, so no log content; see `clone_cluster.rs`
//! for the identity and the RBAC refusal).
//! - §6.P.3: a full volume → `clone-volume-full` and the end of the log;
//! - §6.P.8, T2: `https://user:<secret>@host/repo` → `https://***@host/repo`;
//! - §6.P.9, T7: the seventh check in a minute → `429`, and nothing read;
//!   a 10 MiB log → 64 KiB at most, `limitBytes` and `tailLines` asked;
//! - T4 (extended to the log): `GET`s only, to the workspace's pods and the
//!   clone container's log, in the viewer's namespace;
//! - T5: no parameter names a container; a pod of another workspace and a
//!   main container are never read;
//! - T6: markup in the log comes back as text.

mod common;

use std::sync::Arc;

use catalog_api::clone_log::MAX_BYTES;
use common::{
    CLONE_LOG, Portal, Seen, TestClients, dashboard, json, log_apiserver, portal_with, secret,
};
use testkit::oidc::FakeIssuer;

async fn portal(seen: &Seen) -> (Portal, String) {
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), log_apiserver(seen.clone()));
    let portal = portal_with(FakeIssuer::start().await, clients, Some(dashboard())).await;
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;
    (portal, max)
}

async fn check(portal: &Portal, max: &str, name: &str) -> serde_json::Value {
    let res = portal
        .get(
            &format!("/api/v1/me/workspaces/{name}/clone-check"),
            Some(max),
        )
        .await;
    assert_eq!(res.status(), 200, "{name}");
    json(res).await
}

#[tokio::test]
async fn a_full_volume_is_diagnosed_masked_and_read_as_the_viewer_only() {
    let seen: Seen = Arc::default();
    let (portal, max) = portal(&seen).await;

    // §6.P.3: the diagnostic, then the end of the log.
    let body = check(&portal, &max, "cloned").await;
    assert_eq!(body["outcome"], "read");
    assert_eq!(body["diagnostic"], "clone-volume-full");
    assert_eq!(body["container"], "project-clone");
    let log = body["log"].as_str().unwrap();
    assert!(log.contains("fatal: write error: No space left on device"));
    assert!(log.starts_with(CLONE_LOG.lines().next().unwrap()));
    // §6.P.8, T2: the credential is masked, visibly; nowhere in the answer.
    assert!(log.contains("https://***@host/repo"), "{log}");
    assert!(!body.to_string().contains(&secret()));
    // T6: markup is text in a JSON string.
    assert!(log.contains("<script>alert(1)</script>"));

    // T5: the pod of another workspace and the main container are not read.
    let requests = seen.lock().unwrap().clone();
    let logs: Vec<&String> = requests
        .iter()
        .map(|(_, uri)| uri)
        .filter(|u| u.contains("/log"))
        .collect();
    assert_eq!(logs.len(), 1, "{requests:?}");
    assert!(
        logs[0].starts_with("/api/v1/namespaces/dev-ws-max/pods/w1-a/log?"),
        "{}",
        logs[0]
    );
    // T7: the bounds are asked of the apiserver.
    for part in [
        "container=project-clone",
        "tailLines=200",
        "limitBytes=65536",
    ] {
        assert!(logs[0].contains(part), "{}", logs[0]);
    }
    assert!(
        !requests
            .iter()
            .any(|(_, u)| u.contains("intruder") || u.contains("tools"))
    );

    // No pod, no clone container, stopped, refused: explained, nothing more read.
    seen.lock().unwrap().clear();
    assert_eq!(check(&portal, &max, "gone").await["outcome"], "gone");
    assert_eq!(check(&portal, &max, "stopped").await["outcome"], "gone");
    let none = check(&portal, &max, "noclone").await;
    assert_eq!(none["outcome"], "noClone");
    assert_eq!(none["log"], serde_json::Value::Null);
    assert_eq!(check(&portal, &max, "refused").await["outcome"], "refused");
    let requests = seen.lock().unwrap().clone();
    assert!(
        requests
            .iter()
            .filter(|(_, u)| u.contains("/log"))
            .all(|(_, u)| u.contains("/pods/w5-a/log?")),
        "{requests:?}"
    );

    // T4: GETs only, to the reads of §5.1, in the viewer's namespace.
    let all = seen.lock().unwrap().clone();
    for (method, uri) in &all {
        assert_eq!(method, "GET", "{uri}");
        let path = uri.split('?').next().unwrap();
        assert!(
            path == "/apis/workspace.devfile.io/v1alpha2/namespaces/dev-ws-max/devworkspaces"
                || path == "/api/v1/namespaces/dev-ws-max/pods"
                || (path.starts_with("/api/v1/namespaces/dev-ws-max/pods/")
                    && path.ends_with("/log")),
            "{uri}"
        );
    }
}

#[tokio::test]
async fn t7_a_huge_log_is_cut_and_the_seventh_check_is_refused() {
    let seen: Seen = Arc::default();
    let (portal, max) = portal(&seen).await;

    let body = check(&portal, &max, "huge").await;
    assert_eq!(body["outcome"], "read");
    assert!(body["log"].as_str().unwrap().len() <= MAX_BYTES);

    // T5: a container cannot be named: the parameter is ignored.
    let res = portal
        .get(
            "/api/v1/me/workspaces/cloned/clone-check?container=tools",
            Some(&max),
        )
        .await;
    assert_eq!(res.status(), 200);
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(_, u)| !u.contains("container=tools"))
    );
    // A malformed name: 400, before counting; an absent one: 404, counted.
    assert_eq!(
        portal
            .get("/api/v1/me/workspaces/Bad%20Name/clone-check", Some(&max))
            .await
            .status(),
        400
    );
    for _ in 0..3 {
        assert_eq!(
            portal
                .get("/api/v1/me/workspaces/absent/clone-check", Some(&max))
                .await
                .status(),
            404
        );
    }
    check(&portal, &max, "gone").await;

    // §6.P.9: six checks in the minute; the seventh → 429, nothing sent.
    let before = seen.lock().unwrap().len();
    let res = portal
        .get("/api/v1/me/workspaces/cloned/clone-check", Some(&max))
        .await;
    assert_eq!(res.status(), 429);
    assert_eq!(json(res).await["error"], "too_many_requests");
    assert_eq!(seen.lock().unwrap().len(), before);
}

#[tokio::test]
async fn off_or_signed_out_the_check_reads_nothing() {
    let seen: Seen = Arc::default();
    let mut clients = TestClients::default();
    clients
        .0
        .insert("max@weebo.internal".into(), log_apiserver(seen.clone()));
    let portal = portal_with(FakeIssuer::start().await, clients, None).await;
    let max = portal.login("max@weebo.internal", &["weebo_user"]).await;
    let path = "/api/v1/me/workspaces/cloned/clone-check";
    assert_eq!(portal.get(path, Some(&max)).await.status(), 404);
    assert_eq!(portal.get(path, None).await.status(), 401);
    assert!(seen.lock().unwrap().is_empty());
}
