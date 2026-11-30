use super::*;
use crate::config::DashboardConfig;

fn dash() -> Dashboard {
    let config = DashboardConfig {
        enabled: true,
        workspace_namespace: "dev-ws-{username}".into(),
        che_url: "https://cde.dev.weebo.poc/".into(),
        dormant_after: "30d".into(),
        volume_watch: 0.85,
        log_tail_lines: 200,
        host_brick: None,
        mirror_brick: None,
    };
    Dashboard::from_config(Some(&config)).unwrap().unwrap()
}

fn dw(value: serde_json::Value) -> DevWorkspace {
    serde_json::from_value(value).unwrap()
}

fn now() -> Timestamp {
    "2026-11-29T12:00:00Z".parse().unwrap()
}

/// The `Failed` workspace of RFC 0009 [R3], its message recorded.
const FAILED_MOUNT: &str = include_str!("../../tests/fixtures/failed-mount-message.txt");

fn event(object: &str, reason: &str, message: &str, at: &str) -> Event {
    serde_json::from_value(serde_json::json!({
        "metadata": { "name": format!("{object}.{reason}") },
        "involvedObject": { "kind": "Pod", "name": object },
        "reason": reason, "message": message, "type": "Warning",
        "lastTimestamp": at,
    }))
    .unwrap()
}

#[test]
fn off_unless_enabled() {
    assert!(Dashboard::from_config(None).unwrap().is_none());
    let mut config = DashboardConfig {
        enabled: false,
        workspace_namespace: "dev-ws-{username}".into(),
        che_url: "https://cde.dev.weebo.poc".into(),
        dormant_after: "30d".into(),
        volume_watch: 0.85,
        log_tail_lines: 200,
        host_brick: None,
        mirror_brick: None,
    };
    assert!(Dashboard::from_config(Some(&config)).unwrap().is_none());
    config.enabled = true;
    assert!(Dashboard::from_config(Some(&config)).unwrap().is_some());
}

/// §7.3, V7: a username that gives no DNS label reads nothing.
#[test]
fn the_namespace_comes_from_the_username_and_must_be_a_dns_label() {
    let d = dash();
    assert_eq!(d.namespace_for(Some("max")).as_deref(), Some("dev-ws-max"));
    for bad in [
        "Max",
        "max.other",
        "../dev-ws-other",
        "max/x",
        "",
        "max-",
        &"a".repeat(57),
    ] {
        assert_eq!(d.namespace_for(Some(bad)), None, "{bad}");
    }
    assert_eq!(d.namespace_for(None), None);
}

#[test]
fn states_follow_the_phase() {
    for (phase, state) in [
        (Some("Running"), WorkspaceState::Running),
        (Some("Starting"), WorkspaceState::Starting),
        (Some("Stopping"), WorkspaceState::Stopping),
        (Some("Terminating"), WorkspaceState::Stopping),
        (Some("Stopped"), WorkspaceState::Stopped),
        (Some("Failed"), WorkspaceState::Failed),
        (Some("Failing"), WorkspaceState::Failed),
        (Some("Paused"), WorkspaceState::Unknown),
        (None, WorkspaceState::Unknown),
    ] {
        assert_eq!(state_of(phase), state, "{phase:?}");
    }
}

fn value_of(w: &Workspace, name: &str) -> (CheckState, String) {
    let c = w.checks.iter().find(|c| c.name == name).unwrap();
    (c.value, c.reason.clone())
}

/// Each check for each value (RFC 0009 §14, « Unitaire »).
#[test]
fn the_three_checks_for_each_value() {
    let d = dash();
    let at = |phase: &str, since: Option<&str>, contract: Option<&str>| {
        let mut annotations = serde_json::Map::new();
        if let Some(c) = contract {
            annotations.insert(CONTRACT.into(), c.into());
        }
        let conditions: Vec<serde_json::Value> = since
            .map(|t| serde_json::json!({ "type": "Started", "status": "False", "lastTransitionTime": t }))
            .into_iter()
            .collect();
        d.summary(
            &dw(serde_json::json!({
                "metadata": { "name": "w", "annotations": annotations },
                "spec": { "started": false },
                "status": { "phase": phase, "conditions": conditions }
            })),
            "dev-ws-max",
            &[],
            &Usage::Off,
            now(),
        )
    };
    let failed = at("Failed", None, None);
    assert_eq!(value_of(&failed, "workspace-failed").0, CheckState::Todo);
    assert_eq!(
        value_of(&at("Running", None, None), "workspace-failed").0,
        CheckState::Ok
    );

    let old = at("Stopped", Some("2026-10-20T12:00:00Z"), None);
    assert_eq!(
        value_of(&old, "workspace-dormant"),
        (CheckState::Watch, "Dormant".into())
    );
    let recent = at("Stopped", Some("2026-11-20T12:00:00Z"), None);
    assert_eq!(value_of(&recent, "workspace-dormant").0, CheckState::Ok);
    let undated = at("Stopped", None, None);
    assert_eq!(
        value_of(&undated, "workspace-dormant").0,
        CheckState::Unknown
    );
    let running = at("Running", Some("2026-01-01T00:00:00Z"), None);
    assert_eq!(value_of(&running, "workspace-dormant").0, CheckState::Ok);

    for (contract, value, reason) in [
        (Some("outdated"), CheckState::Todo, "Outdated"),
        (Some("current"), CheckState::Ok, "Current"),
        (Some("unknown"), CheckState::Unknown, "Unknown"),
        (Some("<b>good</b>"), CheckState::Unknown, "Unknown"),
        (None, CheckState::Unknown, "NotWritten"),
    ] {
        assert_eq!(
            value_of(&at("Running", None, contract), "workspace-contract"),
            (value, reason.into()),
            "{contract:?}"
        );
    }
}

#[test]
fn since_is_the_latest_known_change() {
    let w = dw(serde_json::json!({
        "metadata": { "name": "w", "annotations": { CHE_UPDATED: "2026-11-21T08:00:00.000Z" } },
        "spec": {},
        "status": { "phase": "Stopped", "conditions": [
            { "type": "A", "lastTransitionTime": "2026-11-20T08:00:00Z" },
            { "type": "B" }
        ] }
    }));
    assert_eq!(
        since_of(&w).unwrap(),
        "2026-11-21T08:00:00Z".parse::<Timestamp>().unwrap()
    );
}

/// §6.P.2: `FailedMount` in the message → `volume-mount-failed`, and the
/// message stays, as is.
#[test]
fn a_failed_mount_message_is_diagnosed_and_kept_raw() {
    let w = dash().summary(
        &dw(serde_json::json!({
            "metadata": { "name": "weebodevimagekubedock" }, "spec": {},
            "status": { "phase": "Failed", "message": FAILED_MOUNT }
        })),
        "dev-ws-max",
        &[],
        &Usage::Off,
        now(),
    );
    assert_eq!(w.diagnostics.len(), 1);
    assert_eq!(w.diagnostics[0].name, "volume-mount-failed");
    assert_eq!(w.diagnostics[0].source, DiagnosticSource::Message);
    assert_eq!(w.diagnostics[0].raw, FAILED_MOUNT);
    assert_eq!(w.message.as_deref(), Some(FAILED_MOUNT));
}

/// The third source: an event about the workspace's pods; another
/// workspace's events do not count.
#[test]
fn a_failed_mount_event_of_its_own_pods_is_diagnosed() {
    let d = dash();
    let events = recent_events(vec![
        event(
            "workspaceaaaa-5f7d-xyz",
            "FailedMount",
            "MountVolume.MountDevice failed for volume \"pvc-1\"",
            "2026-11-29T11:00:00Z",
        ),
        event(
            "workspacebbbb-1-2",
            "Scheduled",
            "assigned",
            "2026-11-29T11:30:00Z",
        ),
    ]);
    let mine = |id: &str| {
        d.summary(
            &dw(serde_json::json!({
                "metadata": { "name": id }, "spec": {},
                "status": { "phase": "Starting", "devworkspaceId": id }
            })),
            "dev-ws-max",
            &events,
            &Usage::Off,
            now(),
        )
    };
    let a = mine("workspaceaaaa");
    assert_eq!(a.diagnostics[0].source, DiagnosticSource::Event);
    assert!(a.diagnostics[0].raw.starts_with("FailedMount: MountVolume"));
    assert!(mine("workspacebbbb").diagnostics.is_empty());
    // A prefix of another id is not its pods.
    assert!(mine("workspaceaa").diagnostics.is_empty());
    let unknown = d.summary(
        &dw(serde_json::json!({ "metadata": { "name": "x" }, "spec": {}, "status": {} })),
        "dev-ws-max",
        &events,
        &Usage::Off,
        now(),
    );
    assert!(unknown.diagnostics.is_empty());
}

#[test]
fn only_the_fifty_most_recent_events_are_kept() {
    let events: Vec<Event> = (0..120)
        .map(|i| {
            event(
                &format!("p{i}"),
                "R",
                "m",
                &format!("2026-11-29T10:{:02}:00Z", i % 60),
            )
        })
        .collect();
    let kept = recent_events(events);
    assert_eq!(kept.len(), EVENTS);
    assert!(kept.iter().all(|e| event_time(e).unwrap()
        >= "2026-11-29T10:35:00Z".parse::<Timestamp>().unwrap()));
}

/// T6: a hostile message is data. It is returned as written, for the page
/// to show as text; a fake diagnostic in it triggers nothing but a
/// sentence, the raw message under it.
#[test]
fn a_hostile_message_is_returned_as_text_and_triggers_nothing() {
    let hostile = "<script>alert(1)</script> FailedMount <img src=x onerror=alert(2)>";
    let w = dash().summary(
        &dw(serde_json::json!({
            "metadata": { "name": "w" }, "spec": {},
            "status": { "phase": "Running", "message": hostile,
                        "mainUrl": "https://cde.dev.weebo.poc/max/w/3100/" }
        })),
        "dev-ws-max",
        &[],
        &Usage::Off,
        now(),
    );
    assert_eq!(w.message.as_deref(), Some(hostile));
    assert_eq!(w.diagnostics[0].raw, hostile);
    // The button is still Che's IDE: a message changes no link.
    assert_eq!(w.open.url, "https://cde.dev.weebo.poc/max/w/3100/");
    let json = serde_json::to_string(&w).unwrap();
    assert!(json.contains("<script>alert(1)</script>"));
}

/// T8, §6.P.5: the IDE only on Che's host, else Che's page that starts it.
#[test]
fn the_button_never_leaves_che() {
    let d = dash();
    let open = |phase: &str, url: Option<&str>| {
        d.open_link(
            &dw(serde_json::json!({
                "metadata": { "name": "weebo-si" }, "spec": {},
                "status": { "phase": phase, "mainUrl": url }
            })),
            "dev-ws-max",
        )
    };
    let start = OpenLink {
        url: "https://cde.dev.weebo.poc/dashboard/#/ide/dev-ws-max/weebo-si".into(),
        kind: OpenKind::Start,
    };
    assert_eq!(
        open(
            "Running",
            Some("https://cde.dev.weebo.poc/max/weebo-si/3100/")
        ),
        OpenLink {
            url: "https://cde.dev.weebo.poc/max/weebo-si/3100/".into(),
            kind: OpenKind::Ide
        }
    );
    for evil in [
        "https://evil.example/",
        "http://cde.dev.weebo.poc/max/",
        "https://cde.dev.weebo.poc.evil.example/",
        "https://cde.dev.weebo.poc@evil.example/",
        "https://evil.example/?https://cde.dev.weebo.poc",
        "javascript:alert(1)//https://cde.dev.weebo.poc/",
        "//cde.dev.weebo.poc/",
    ] {
        assert_eq!(open("Running", Some(evil)), start, "{evil}");
    }
    assert_eq!(
        open("Stopped", Some("https://cde.dev.weebo.poc/max/")),
        start
    );
    assert_eq!(open("Failed", None), start);
}

/// Phase 2: what the devfile asks for, bounded; the hardening's notes as
/// written.
#[test]
fn the_detail_shows_what_is_asked_and_what_the_hardening_wrote() {
    let many: Vec<String> = (0..40).map(|i| format!("k{i}")).collect();
    let w = dw(serde_json::json!({
        "metadata": { "name": "weebo-si", "annotations": {
            CONTRACT: "outdated", CONTRACT_REASON: "contract-older",
            DWOC_PIN: "added;team=<none>;key=baseline",
            IMAGE_REWRITE: "tools=quay.io/devfile/universal-developer-image"
        } },
        "spec": { "template": {
            "attributes": { NETWORK_PROFILES: "dev-registries, git ,", TEAM_TOOLS: many },
            "components": [
                { "name": "tools", "container": { "endpoints": [
                    { "name": "a", "attributes": { ENDPOINT_ACCESS: "team" } },
                    { "name": "b", "attributes": { ENDPOINT_ACCESS: "team" } },
                    { "name": "c" }
                ] } },
                { "name": "vol", "volume": {} }
            ]
        } },
        "status": { "phase": "Stopped" }
    }));
    let detail = dash().detail(&w, "dev-ws-max", &[], &Usage::Off, now());
    assert_eq!(detail.requested.network_profiles, ["dev-registries", "git"]);
    assert_eq!(detail.requested.team_tools.len(), MAX_KEYS);
    assert_eq!(detail.requested.endpoint_access, ["team"]);
    assert_eq!(detail.contract_reason.as_deref(), Some("contract-older"));
    assert_eq!(
        detail.dwoc_pin.as_deref(),
        Some("added;team=<none>;key=baseline")
    );
    assert!(detail.image_rewrite.is_some());
    assert_eq!(
        value_of(&detail.workspace, "workspace-contract").0,
        CheckState::Todo
    );
    let empty = dash().detail(
        &dw(serde_json::json!({ "metadata": { "name": "x" }, "spec": { "template": 3 } })),
        "dev-ws-max",
        &[],
        &Usage::Off,
        now(),
    );
    assert_eq!(empty.requested, Requested::default());
}

/// RFC 0009 §4.2: a workspace's repository and a project's location meet
/// on `host/owner/repo`, whatever the URL's spelling.
#[test]
fn repository_urls_meet_on_host_owner_repo() {
    for (url, key) in [
        (
            "https://github.com/batleforc/WeeboDevImage.git",
            Some("github.com/batleforc/weebodevimage"),
        ),
        (
            "git@github.com:batleforc/weebo-si.git",
            Some("github.com/batleforc/weebo-si"),
        ),
        (
            "https://user:s3cret@git.weebo.poc:8443/123org/r/",
            Some("git.weebo.poc/123org/r"),
        ),
        ("https://github.com/123org/r", Some("github.com/123org/r")),
        ("https://github.com/only-owner", None),
        ("not a url", None),
    ] {
        assert_eq!(repo_key(url).as_deref(), key, "{url}");
    }
    let dw: DevWorkspace = serde_json::from_value(serde_json::json!({
        "apiVersion": "workspace.devfile.io/v1alpha2", "kind": "DevWorkspace",
        "metadata": { "name": "w" },
        "spec": { "template": { "projects": [
            { "name": "x", "git": { "remotes": { "origin": "https://github.com/batleforc/WeeboDevImage" } } }
        ] } }
    }))
    .unwrap();
    assert_eq!(
        workspace_repos(&[dw]).into_iter().collect::<Vec<_>>(),
        ["github.com/batleforc/weebodevimage"]
    );
}

fn usage(volumes: &[(&str, u32)]) -> WorkspaceUsageStatus {
    WorkspaceUsageStatus {
        volumes: volumes
            .iter()
            .map(|(pvc, percent)| catalog_api::VolumeUsage {
                pvc: (*pvc).into(),
                size: 10_737_418_240,
                percent: *percent,
            })
            .collect(),
        quota: vec![catalog_api::QuotaUsage {
            resource: "requests.storage".into(),
            used: "20Gi".into(),
            hard: "100Gi".into(),
        }],
    }
}

/// §6.P.4: past `volume_watch` (85 %), `workspace-volume` is « à
/// surveiller », before anything fails; unknown without a reading; the
/// workspace's own PVC first, else the namespace's common one.
#[test]
fn workspace_volume_watches_past_the_threshold_and_is_unknown_without_reading() {
    let w = dw(serde_json::json!({
        "metadata": { "name": "weebo-dotfiles-che" }, "spec": {},
        "status": { "phase": "Running", "devworkspaceId": "workspace3c4d" }
    }));
    let check = |u: Usage| {
        let s = dash().summary(&w, "dev-ws-max", &[], &u, now());
        (value_of(&s, "workspace-volume"), s.volume)
    };
    let full = usage(&[("storage-workspace3c4d", 93), ("claim-devworkspace", 10)]);
    let (value, volume) = check(Usage::Known(full.clone()));
    assert_eq!(value, (CheckState::Watch, "AlmostFull".into()));
    assert_eq!(volume.unwrap().percent, 93);
    // 85 % is not « past » 85 %.
    assert_eq!(
        check(Usage::Known(usage(&[("storage-workspace3c4d", 85)])))
            .0
            .0,
        CheckState::Ok
    );
    // The common PVC when it has no volume of its own.
    let (value, volume) = check(Usage::Known(usage(&[("claim-devworkspace", 68)])));
    assert_eq!(value.0, CheckState::Ok);
    assert_eq!(volume.unwrap().pvc, "claim-devworkspace");
    // Another workspace's volume is not its own.
    let (value, volume) = check(Usage::Known(usage(&[("storage-other", 99)])));
    assert_eq!(value, (CheckState::Unknown, "NoUsage".into()));
    assert!(volume.is_none());
    assert_eq!(
        check(Usage::Unknown).0,
        (CheckState::Unknown, "NoUsage".into())
    );
    // Off (no `longhorn` beat): no filling, and no check at all (§4.1).
    let off = dash().summary(&w, "dev-ws-max", &[], &Usage::Off, now());
    assert!(off.volume.is_none());
    assert!(off.checks.iter().all(|c| c.name != "workspace-volume"));
    // The quotas, on the detail page only; absent when unknown.
    let detail = dash().detail(&w, "dev-ws-max", &[], &Usage::Known(full), now());
    assert_eq!(detail.quota.unwrap()[0].hard, "100Gi");
    assert!(
        dash()
            .detail(&w, "dev-ws-max", &[], &Usage::Unknown, now())
            .quota
            .is_none()
    );
}

/// RFC 0016 T6: the image of the first container, without tag nor digest,
/// bounded, never a control character; no container, no image.
#[test]
fn the_image_is_a_bounded_repository() {
    let t = |image: &str| serde_json::json!({ "components": [{ "name": "a", "volume": {} }, { "name": "b", "container": { "image": image } }] });
    assert_eq!(
        image_repo(&t("registry.internal/weebo/weebodevimage:1.2")).as_deref(),
        Some("registry.internal/weebo/weebodevimage")
    );
    assert_eq!(
        image_repo(&t("host:5000/a/b@sha256:00")).as_deref(),
        Some("host:5000/a/b")
    );
    assert_eq!(image_repo(&t("rust")).as_deref(), Some("rust"));
    assert_eq!(image_repo(&t(&"x".repeat(600))), None);
    assert_eq!(image_repo(&t("a/b\nc")), None);
    assert_eq!(image_repo(&serde_json::json!({ "components": [] })), None);
    assert_eq!(image_repo(&serde_json::json!(null)), None);
}
