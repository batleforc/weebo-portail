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
            ..AppSource::default()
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
    // Phase 2: a chart of another project, its deployed version aligned.
    assert_eq!(
        (
            a.sources[1].chart.as_deref(),
            a.sources[1].chart_version.as_deref()
        ),
        (Some("external-dns"), Some("1.15.0"))
    );
    assert_eq!(
        (
            a.sources[0].chart.as_deref(),
            a.sources[0].chart_version.as_deref()
        ),
        (None, None)
    );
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

/// Phase 2 (§6.P.0): the chart and the version the last deployment ran
/// (`0.3.0`, not `spec`'s `0.4.0`), the images; against the repository's
/// first page of tags, « v0.3.0 (chart), en retard : 4 versions plus
/// récentes ».
#[test]
fn an_oci_chart_gives_its_deployed_version_and_images() {
    use catalog_domain::deploy::{TagPage, artefacts, by_tag};
    let a = view(PORTAL);
    assert_eq!(a.sources[0].chart.as_deref(), Some("weebo-portail"));
    assert_eq!(a.sources[0].chart_version.as_deref(), Some("0.3.0"));
    assert_eq!(
        a.images,
        [
            "ghcr.io/batleforc/weebo-portail:0.3.0",
            "ghcr.io/batleforc/weebo-portail-operator:0.3.0"
        ]
    );
    let page = TagPage {
        tags: [
            "v0.7.0", "v0.6.0", "v0.5.0", "v0.4.0", "v0.3.0", "v0.2.0", "v0.1.0",
        ]
        .iter()
        .map(|t| ((*t).to_owned(), "c".repeat(40)))
        .collect(),
        full: false,
    };
    let b = by_tag(&artefacts(&a, &["weebo-portail".into()]).unwrap(), &page).unwrap();
    assert_eq!(b.deployed.tag.as_deref(), Some("v0.3.0"));
    assert_eq!(b.via, catalog_api::DeployVia::Chart);
    assert_eq!(b.newer_tags.len(), 4);
    assert_eq!(b.state, catalog_api::DeployState::Behind);
}

/// Argo CD's native OCI source names the chart in its `repoURL` only.
#[test]
fn an_oci_repo_url_names_its_chart() {
    let mut raw: serde_json::Value = serde_json::from_str(PORTAL).unwrap();
    raw["spec"]["source"] = serde_json::json!({
        "repoURL": "oci://ghcr.io/batleforc/charts/weebo-portail",
        "targetRevision": "0.4.0"
    });
    let a = application_view(&serde_json::from_value(raw).unwrap());
    assert_eq!(a.sources[0].chart.as_deref(), Some("weebo-portail"));
    assert_eq!(a.sources[0].chart_version.as_deref(), Some("0.3.0"));
}
