//! Operator core (RFC 0007 §5.1). Phase 1: what an Argo CD `Application`
//! becomes in the catalog (RFC 0007 §4.2, « Briques de plateforme »).
//! Phase 2: the declared projects (`component`), their descriptor and
//! their slugs. RFC 0008 phase 1: the Argo CD facets of a project and the
//! `argocd` check (`deploy`). RFC 0007 phase 4: the CRs of angos, BatleHub
//! and Authentik as facets, and the `objects` check (`objects`).

pub mod alerts;
pub mod build;
pub mod changes;
pub mod component;
pub mod deploy;
pub mod descriptor;
pub mod interfaces;
pub mod limit;
pub mod objects;
pub mod operations;
pub mod paths;
pub mod self_service;
pub mod slug;
pub mod technologies;
pub mod usage;

use std::collections::BTreeMap;

use catalog_api::{
    ANNOTATION_DEPENDS_ON, GLOBAL_OWNER, LABEL_OWNER, LABEL_VISIBILITY, MAX_RELATIONS, Relation,
    RelationKind, RelationType, ResourceSpec, Source, safe_link,
};

/// What the domain needs of an Argo CD `Application`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationView {
    pub name: String,
    /// Where the Application lives (the label rule of RFC 0007 §4.2).
    pub namespace: String,
    /// `spec.source.repoURL` and each `spec.sources[].repoURL`.
    pub repo_urls: Vec<String>,
    /// `spec.project`: its Argo CD `AppProject` (RFC 0008 §4.2, decision V1).
    pub project: Option<String>,
    pub labels: BTreeMap<String, String>,
    /// Only `catalog.weebo.io/depends-on` is read (RFC 0016).
    pub annotations: BTreeMap<String, String>,
    pub sync: Option<String>,
    pub health: Option<String>,
    /// `spec.destination.namespace` (RFC 0019 §6.1): where a brick's alerts
    /// are attached from.
    pub destination_namespace: Option<String>,
    /// RFC 0017 §4.2: `spec.source`, or each `spec.sources[i]`, with the
    /// revisions Argo CD gives it (aligned at read time).
    pub sources: Vec<AppSource>,
    /// `deployedAt` of the last `status.history[]` element.
    pub deployed_at: Option<String>,
    /// `status.summary.images` (16 read, 256 characters each): path 2.
    pub images: Vec<String>,
}

/// One source of an Application and its revisions, each a commit
/// (`^[0-9a-f]{40}$` or `{64}`) or nothing: an OCI digest is never one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppSource {
    pub repo_url: String,
    /// `targetRevision` as written; empty when absent.
    pub target_revision: String,
    /// Its revision in the last `status.history[]`: the version shown.
    pub deployed: Option<String>,
    /// Its `status.sync.revision(s)`: the revision compared (RFC 0017 §4.2).
    pub synced: Option<String>,
    /// A Helm source: its chart name (`chart`, or the last segment of an
    /// `oci://` `repoURL` without one), path 2.
    pub chart: Option<String>,
    /// Its `targetRevision` in the last `status.history[]`: the chart
    /// version actually deployed, not the one `spec` asks (§6.P.0).
    pub chart_version: Option<String>,
}

/// A full commit id: 40 (SHA-1) or 64 (SHA-256) lower-case hex digits.
pub fn is_commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The source whose commit a brick shows (RFC 0017 §4.2, « Briques »): the
/// first with a deployed commit, and its `repo_key` when that key is plain
/// `host/path` (no credentials, no query: threat T7).
fn deployed_source(app: &ApplicationView) -> Option<(&str, Option<String>)> {
    let s = app.sources.iter().find(|s| s.deployed.is_some())?;
    let key = deploy::repo_key(&s.repo_url).filter(|k| {
        k.len() <= 512
            && k.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
    });
    Some((s.deployed.as_deref()?, key))
}

/// Where a brick is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Placement {
    /// `catalog-public`: every signed-in user reads it.
    Public,
    /// `catalog-unclaimed`: admins only, by their usual rights.
    Unclaimed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brick {
    /// The `Resource`'s name: the Application's (already a DNS name).
    pub name: String,
    pub placement: Placement,
    pub spec: ResourceSpec,
}

/// The settings of the `argocd` source.
#[derive(Clone, Debug)]
pub struct ArgocdSettings {
    /// The namespace the Applications live in.
    pub namespace: String,
    /// Base URL of Argo CD's UI, for the brick's link.
    pub url: String,
}

/// Most warnings a brick keeps, and the references read at most from an
/// annotation the Application's author writes (threat T2 of RFC 0016).
const MAX_RELATION_WARNINGS: usize = 8;
const MAX_ANNOTATED: usize = 256;

/// RFC 0016 §4.2: the `depends-on` annotation, as references of RFC 0014
/// (`resource` by default), 32 kept; what is left out is said, never refused.
fn brick_relations(app: &ApplicationView) -> (Vec<Relation>, Vec<String>) {
    let Some(raw) = app.annotations.get(ANNOTATION_DEPENDS_ON) else {
        return (Vec::new(), Vec::new());
    };
    let mut relations = Vec::new();
    let mut warnings = Vec::new();
    let mut declared = 0_usize;
    for (i, item) in raw
        .split(',')
        .map(str::trim)
        .take(MAX_ANNOTATED)
        .enumerate()
    {
        if item.is_empty() {
            continue;
        }
        match descriptor::entity_ref(item, RelationKind::Resource) {
            Some((kind, team, name)) => {
                declared = declared.saturating_add(1);
                if relations.len() < MAX_RELATIONS {
                    relations.push(Relation {
                        type_: RelationType::DependsOn,
                        kind,
                        team,
                        name,
                    });
                }
            }
            None => {
                let shown: String = item.chars().take(64).collect();
                warnings.push(format!(
                    "{ANNOTATION_DEPENDS_ON}[{i}] {shown:?} is not a valid reference: dropped"
                ));
            }
        }
    }
    if declared > relations.len() {
        warnings.push(format!(
            "{declared} relations declared, {} kept",
            relations.len()
        ));
    }
    warnings.truncate(MAX_RELATION_WARNINGS);
    for w in &mut warnings {
        *w = w.chars().take(256).collect();
    }
    (relations, warnings)
}

/// An Application is public only when labelled exactly
/// `catalog.weebo.io/visibility: public`: the default is closed.
pub fn brick(app: &ApplicationView, settings: &ArgocdSettings) -> Brick {
    let public = app.labels.get(LABEL_VISIBILITY).map(String::as_str) == Some("public");
    let owner = app
        .labels
        .get(LABEL_OWNER)
        .filter(|o| !o.is_empty())
        .map_or(GLOBAL_OWNER, String::as_str);
    let link = format!(
        "{}/applications/{}/{}",
        settings.url.trim_end_matches('/'),
        settings.namespace,
        app.name
    );
    let (relations, relation_warnings) = brick_relations(app);
    let (revision, deployed_from) =
        deployed_source(app).map_or((None, None), |(rev, key)| (Some(rev.to_owned()), key));
    Brick {
        name: app.name.clone(),
        placement: if public {
            Placement::Public
        } else {
            Placement::Unclaimed
        },
        spec: ResourceSpec {
            source: Source::Argocd,
            title: app.name.clone(),
            owner: owner.to_owned(),
            sync: app.sync.clone(),
            health: app.health.clone(),
            link: safe_link(&link).map(str::to_owned),
            relations,
            relation_warnings,
            revision,
            deployed_at: app.deployed_at.clone(),
            deployed_from,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> ArgocdSettings {
        ArgocdSettings {
            namespace: "argocd".into(),
            url: "https://argo.weebo.poc/".into(),
        }
    }

    fn app(labels: &[(&str, &str)]) -> ApplicationView {
        ApplicationView {
            destination_namespace: None,
            name: "eclipse-che-operator".into(),
            namespace: "argocd".into(),
            repo_urls: Vec::new(),
            project: None,
            labels: labels
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            annotations: Default::default(),
            sync: Some("OutOfSync".into()),
            health: Some("Healthy".into()),
            sources: Vec::new(),
            deployed_at: None,
            images: Vec::new(),
        }
    }

    /// T7 (RFC 0017): a brick names the repository of its deployment by
    /// `repo_key` only: no user, no token, no query; and its commit.
    #[test]
    fn deployed_from_has_no_credentials() {
        let commit = "5129c0cf".repeat(5);
        let mut a = app(&[]);
        a.deployed_at = Some("2026-12-03T10:52:10Z".into());
        for (url, want) in [
            (
                "https://bot:s3cret@git.batleforc.fr/batleforc/weebo-si.git",
                Some("git.batleforc.fr/batleforc/weebo-si"),
            ),
            (
                "ssh://git@git.batleforc.fr:2222/batleforc/weebo-si",
                Some("git.batleforc.fr/batleforc/weebo-si"),
            ),
            (
                "https://git.batleforc.fr/batleforc/weebo-si?token=abc",
                None,
            ),
            ("https://git.batleforc.fr/batleforc/weebo-si#frag", None),
        ] {
            a.sources = vec![AppSource {
                repo_url: url.into(),
                target_revision: "develop".into(),
                deployed: Some(commit.clone()),
                synced: None,
                ..Default::default()
            }];
            let spec = brick(&a, &settings()).spec;
            assert_eq!(spec.deployed_from.as_deref(), want, "{url}");
            assert_eq!(spec.revision.as_deref(), Some(commit.as_str()));
            assert_eq!(spec.deployed_at.as_deref(), Some("2026-12-03T10:52:10Z"));
            let json = serde_json::to_string(&spec).unwrap();
            assert!(
                !json.contains("s3cret") && !json.contains("token"),
                "{json}"
            );
        }
        // No deployed commit (an OCI digest, never deployed): nothing named.
        a.sources[0].deployed = None;
        let spec = brick(&a, &settings()).spec;
        assert_eq!((spec.revision, spec.deployed_from), (None, None));
    }

    /// RFC 0016 §4.2, T2: the annotation's references, `resource` by
    /// default; what is left out is said, 32 kept, never a refusal.
    #[test]
    fn hostile_brick_annotation_is_bounded() {
        let mut a = app(&[]);
        a.annotations.insert(
            ANNOTATION_DEPENDS_ON.into(),
            "dex, resource:traefik , component:weebo/weebodevimage,, Resource:Foo!, <script>"
                .into(),
        );
        let b = brick(&a, &settings());
        let got: Vec<(RelationKind, Option<&str>, &str)> = b
            .spec
            .relations
            .iter()
            .map(|r| (r.kind, r.team.as_deref(), r.name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (RelationKind::Resource, None, "dex"),
                (RelationKind::Resource, None, "traefik"),
                (RelationKind::Component, Some("weebo"), "weebodevimage"),
            ]
        );
        assert_eq!(b.spec.relation_warnings.len(), 2);
        assert!(b.spec.relation_warnings[0].contains("[4] \"Resource:Foo!\""));
        let many = (0..40)
            .map(|i| format!("b{i}"))
            .collect::<Vec<_>>()
            .join(",");
        a.annotations.insert(ANNOTATION_DEPENDS_ON.into(), many);
        let b = brick(&a, &settings());
        assert_eq!(b.spec.relations.len(), MAX_RELATIONS);
        assert_eq!(b.spec.relation_warnings, ["40 relations declared, 32 kept"]);
        let huge = vec!["x!"; 10_000].join(",");
        a.annotations.insert(ANNOTATION_DEPENDS_ON.into(), huge);
        let b = brick(&a, &settings());
        assert!(b.spec.relations.is_empty());
        assert_eq!(b.spec.relation_warnings.len(), MAX_RELATION_WARNINGS);
        assert!(
            b.spec
                .relation_warnings
                .iter()
                .all(|w| w.chars().count() <= 256)
        );
        // Without the annotation, nothing: today's brick.
        assert!(brick(&app(&[]), &settings()).spec.relations.is_empty());
    }

    #[test]
    fn a_labelled_application_is_a_public_brick() {
        let b = brick(&app(&[(LABEL_VISIBILITY, "public")]), &settings());
        assert_eq!(b.placement, Placement::Public);
        assert_eq!(b.spec.owner, GLOBAL_OWNER);
        assert_eq!(b.spec.sync.as_deref(), Some("OutOfSync"));
        assert_eq!(
            b.spec.link.as_deref(),
            Some("https://argo.weebo.poc/applications/argocd/eclipse-che-operator")
        );
    }

    /// Closed by default: no label, or any other value, stays unclaimed.
    #[test]
    fn anything_but_public_stays_unclaimed() {
        for labels in [
            &[][..],
            &[(LABEL_VISIBILITY, "Public")],
            &[(LABEL_VISIBILITY, "true")],
        ] {
            assert_eq!(
                brick(&app(labels), &settings()).placement,
                Placement::Unclaimed
            );
        }
    }

    #[test]
    fn the_owner_label_names_the_team() {
        let b = brick(&app(&[(LABEL_OWNER, "weebo")]), &settings());
        assert_eq!(b.spec.owner, "weebo");
    }

    /// T9: a non-https Argo CD URL gives no link rather than a hostile one.
    #[test]
    fn a_non_https_base_gives_no_link() {
        let settings = ArgocdSettings {
            url: "javascript:alert(1)//".into(),
            ..settings()
        };
        assert_eq!(brick(&app(&[]), &settings).spec.link, None);
    }
}
