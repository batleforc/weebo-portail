//! Operator core (RFC 0007 §5.1). Phase 1: what an Argo CD `Application`
//! becomes in the catalog (RFC 0007 §4.2, « Briques de plateforme »).
//! Phase 2: the declared projects (`component`), their descriptor and
//! their slugs. RFC 0008 phase 1: the Argo CD facets of a project and the
//! `argocd` check (`deploy`). RFC 0007 phase 4: the CRs of angos, BatleHub
//! and Authentik as facets, and the `objects` check (`objects`).

pub mod build;
pub mod component;
pub mod deploy;
pub mod descriptor;
pub mod interfaces;
pub mod objects;
pub mod paths;
pub mod self_service;
pub mod slug;
pub mod technologies;
pub mod usage;

use std::collections::BTreeMap;

use catalog_api::{GLOBAL_OWNER, LABEL_OWNER, LABEL_VISIBILITY, ResourceSpec, Source, safe_link};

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
    pub sync: Option<String>,
    pub health: Option<String>,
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
            name: "eclipse-che-operator".into(),
            namespace: "argocd".into(),
            repo_urls: Vec::new(),
            project: None,
            labels: labels
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            sync: Some("OutOfSync".into()),
            health: Some("Healthy".into()),
        }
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
