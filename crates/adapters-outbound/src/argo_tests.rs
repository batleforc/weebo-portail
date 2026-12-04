//! `ArgoApplications` against recorded Applications of weebo-si's Argo CD
//! (RFC 0017 §6.P.0): what the domain reads of them.

use super::*;

const FORGEJO: &str = include_str!("../../testkit/fixtures/argocd/application-forgejo.json");
const GATEWAY: &str = include_str!("../../testkit/fixtures/argocd/application-multi-source.json");
const PORTAL: &str = include_str!("../../testkit/fixtures/argocd/application-oci-chart.json");

fn view(json: &str) -> ApplicationView {
    application_view(&serde_json::from_str(json).expect("a recorded Application"))
}

/// §6.P.0: `forgejo` of weebo-si; the version from the last history
/// element, the compared revision from `sync`, which runs ahead.
#[test]
fn a_single_source_application_reads_history_and_sync() {
    let a = view(FORGEJO);
    assert_eq!(a.name, "forgejo");
    assert_eq!(
        a.sources,
        [AppSource {
            repo_url: "https://git.batleforc.fr/batleforc/weebo-si".into(),
            target_revision: "develop".into(),
            deployed: Some("c344ff9a1b2c3d4e5f60718293a4b5c6d7e8f901".into()),
            synced: Some("5129c0cf6a7b8c9d0e1f2a3b4c5d6e7f80912345".into()),
        }]
    );
    assert_eq!(a.deployed_at.as_deref(), Some("2026-12-03T10:52:10Z"));
    assert_eq!(a.sync.as_deref(), Some("Synced"));
}

/// §6.P.0: `weebo-si-endpoint-gateway`, two sources, `revisions` aligned
/// with `spec.sources`.
#[test]
fn a_multi_source_application_aligns_its_revisions() {
    let a = view(GATEWAY);
    let got: Vec<(&str, Option<&str>, Option<&str>)> = a
        .sources
        .iter()
        .map(|s| {
            (
                s.repo_url.as_str(),
                s.deployed.as_deref(),
                s.synced.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                "https://git.batleforc.fr/batleforc/weebo-si",
                Some("5129c0cf6a7b8c9d0e1f2a3b4c5d6e7f80912345"),
                Some("5129c0cf6a7b8c9d0e1f2a3b4c5d6e7f80912345"),
            ),
            // A Helm repository: its revision is a chart version.
            ("https://kubernetes-sigs.github.io/external-dns", None, None),
        ]
    );
    assert_eq!(a.sources[1].target_revision, "1.15.0");
}

/// §6.P.0: weebo-portail by its OCI chart: `history[-1].revision` is a
/// digest, never a commit; nothing to show on path 1.
#[test]
fn an_oci_chart_revision_is_not_a_commit() {
    let a = view(PORTAL);
    assert_eq!(a.sources.len(), 1);
    assert_eq!(a.sources[0].deployed, None);
    assert_eq!(a.sources[0].synced, None);
    assert_eq!(a.sources[0].target_revision, "0.4.0");
    assert_eq!(a.deployed_at.as_deref(), Some("2026-11-30T19:40:00Z"));
    assert_eq!(a.sync.as_deref(), Some("OutOfSync"));
}
