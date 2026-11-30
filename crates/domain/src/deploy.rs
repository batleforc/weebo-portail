//! The Déploiement tab of a project (RFC 0008 phase 1): the Argo CD
//! Applications that deploy it (its facets, RFC 0007 §4.2) and the `argocd`
//! check drawn from them. Pure functions: the Applications come in.

use catalog_api::{Check, CheckValue, ComponentStatus, Facet, LABEL_COMPONENT, MAX_FACETS, Source};

use crate::{ApplicationView, ArgocdSettings, brick};

/// Name of the check (RFC 0008 §4.2, « Les contrôles de départ »).
pub const ARGOCD_CHECK: &str = "argocd";
/// Applications named in a check's message; the rest are counted.
const NAMED: usize = 8;

/// A repository URL reduced to `host/owner/repo`, lower case: `https://`,
/// `ssh://git@…:port`, `git@host:` and a trailing `.git` or `/` all give
/// the same key. `None` for what has no host and path.
pub fn repo_key(url: &str) -> Option<String> {
    let url = url.trim().to_lowercase();
    let rest = url
        .split_once("://")
        .map_or_else(|| url.replacen(':', "/", 1), |(_, r)| r.to_owned());
    let rest = rest.rsplit_once('@').map_or(rest.as_str(), |(_, r)| r);
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (host, path) = rest.split_once('/')?;
    // A port is not part of the repository's identity.
    let host = host.split(':').next().unwrap_or(host);
    (!host.is_empty() && path.contains('/')).then(|| format!("{host}/{path}"))
}

/// The Applications that deploy the project `namespace/name`, sorted by
/// name, 32 at most (threat T13). An Application belongs to it by the URL
/// of a **confirmed** location, or by the label
/// `catalog.weebo.io/component: <namespace>.<name>` when its namespace may
/// say so (`label_allowed`: the team's own, or one without team).
pub fn argocd_facets(
    namespace: &str,
    name: &str,
    status: &ComponentStatus,
    apps: &[ApplicationView],
    settings: &ArgocdSettings,
    label_allowed: impl Fn(&str) -> bool,
) -> Vec<Facet> {
    let repos: Vec<String> = status
        .locations
        .iter()
        .filter(|l| l.confirmed)
        .filter_map(|l| l.url.as_deref().and_then(repo_key))
        .collect();
    let label = format!("{namespace}.{name}");
    let mut facets: Vec<Facet> = apps
        .iter()
        .filter(|a| {
            let by_repo = a
                .repo_urls
                .iter()
                .filter_map(|u| repo_key(u))
                .any(|k| repos.contains(&k));
            let by_label =
                a.labels.get(LABEL_COMPONENT) == Some(&label) && label_allowed(&a.namespace);
            by_repo || by_label
        })
        .map(|a| {
            let spec = brick(a, settings).spec;
            Facet {
                source: Source::Argocd,
                name: a.name.clone(),
                sync: spec.sync,
                health: spec.health,
                link: spec.link,
            }
        })
        .collect();
    facets.sort_by(|a, b| a.name.cmp(&b.name));
    facets.dedup_by(|a, b| a.name == b.name);
    facets.truncate(MAX_FACETS);
    facets
}

/// One Application: `Degraded` is to do, `OutOfSync` to watch,
/// `Synced`/`Healthy` good; anything else (`Progressing`, `Missing`, no
/// status) is no answer, never good.
fn value_of(f: &Facet) -> CheckValue {
    match (f.sync.as_deref(), f.health.as_deref()) {
        (_, Some("Degraded")) => CheckValue::Todo,
        (Some("OutOfSync"), _) => CheckValue::Watch,
        (Some("Synced"), Some("Healthy")) => CheckValue::Ok,
        _ => CheckValue::Unknown,
    }
}

/// The `argocd` check: the worst of the project's Applications. No
/// Application, no check (the line does not exist, RFC 0008 §4.2).
pub fn argocd_check(facets: &[Facet]) -> Option<Check> {
    let worst = facets.iter().map(value_of).min()?;
    let reason = match worst {
        CheckValue::Todo => "Degraded",
        CheckValue::Watch => "OutOfSync",
        CheckValue::Unknown => "NoAnswer",
        CheckValue::Ok => "SyncedHealthy",
    };
    let at_worst: Vec<String> = facets
        .iter()
        .filter(|f| value_of(f) == worst)
        .map(|f| {
            format!(
                "{} is {}/{}",
                f.name,
                f.sync.as_deref().unwrap_or("Unknown"),
                f.health.as_deref().unwrap_or("Unknown")
            )
        })
        .collect();
    let mut message = at_worst
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if let Some(more) = at_worst.len().checked_sub(NAMED).filter(|n| *n > 0) {
        message.push_str(&format!(" (and {more} more)"));
    }
    // The CRD bounds it (Application names go up to 253 characters).
    let message: String = message.chars().take(1024).collect();
    Some(Check {
        name: ARGOCD_CHECK.to_owned(),
        value: worst,
        reason: reason.to_owned(),
        message,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use catalog_api::LocationStatus;

    use super::*;

    fn settings() -> ArgocdSettings {
        ArgocdSettings {
            namespace: "argocd".into(),
            url: "https://argo.weebo.poc".into(),
        }
    }

    fn app(name: &str, repo: &str, sync: &str, health: &str) -> ApplicationView {
        ApplicationView {
            destination_namespace: None,
            name: name.into(),
            namespace: "argocd".into(),
            repo_urls: vec![repo.into()],
            project: None,
            labels: BTreeMap::new(),
            annotations: Default::default(),
            sync: Some(sync.into()),
            health: Some(health.into()),
        }
    }

    fn status(confirmed: bool) -> ComponentStatus {
        ComponentStatus {
            locations: vec![LocationStatus {
                forge: "forgejo".into(),
                slug: "batleforc-org/WeeboDevImage".into(),
                confirmed,
                url: confirmed.then(|| "https://git.weebo.poc/batleforc-org/WeeboDevImage".into()),
                ..LocationStatus::default()
            }],
            ..ComponentStatus::default()
        }
    }

    #[test]
    fn repository_urls_reduce_to_one_key() {
        let key = Some("git.weebo.poc/batleforc-org/weebodevimage".to_owned());
        for url in [
            "https://git.weebo.poc/batleforc-org/WeeboDevImage",
            "https://git.weebo.poc/batleforc-org/WeeboDevImage.git",
            "https://git.weebo.poc/batleforc-org/WeeboDevImage/",
            "ssh://git@git.weebo.poc:2222/batleforc-org/WeeboDevImage.git",
            "git@git.weebo.poc:batleforc-org/WeeboDevImage.git",
        ] {
            assert_eq!(repo_key(url), key, "{url}");
        }
        for bad in ["", "https://", "https://host", "https://host/one", "x"] {
            assert_eq!(repo_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_application_of_a_confirmed_location_is_a_facet() {
        let apps = [
            app(
                "image",
                "https://git.weebo.poc/batleforc-org/WeeboDevImage.git",
                "Synced",
                "Healthy",
            ),
            app(
                "other",
                "https://git.weebo.poc/batleforc-org/weebo-si.git",
                "Synced",
                "Healthy",
            ),
        ];
        let f = argocd_facets(
            "team-weebo",
            "weebodevimage",
            &status(true),
            &apps,
            &settings(),
            |_| true,
        );
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "image");
        assert_eq!(
            f[0].link.as_deref(),
            Some("https://argo.weebo.poc/applications/argocd/image")
        );
        // Not confirmed: its URL ties nothing.
        let f = argocd_facets(
            "team-weebo",
            "weebodevimage",
            &status(false),
            &apps,
            &settings(),
            |_| true,
        );
        assert!(f.is_empty());
    }

    /// RFC 0007 §4.2 (threat T12 of RFC 0008): the label ties an
    /// Application only from a namespace allowed to say so.
    #[test]
    fn the_label_ties_only_from_an_allowed_namespace() {
        let mut labelled = app(
            "che-user-batleforc-test",
            "https://github.com/x/y",
            "OutOfSync",
            "Degraded",
        );
        labelled
            .labels
            .insert(LABEL_COMPONENT.into(), "team-weebo.weebodevimage".into());
        let apps = [labelled];
        let f = argocd_facets(
            "team-weebo",
            "weebodevimage",
            &status(false),
            &apps,
            &settings(),
            |ns| ns == "argocd",
        );
        assert_eq!(f.len(), 1);
        let f = argocd_facets(
            "team-weebo",
            "weebodevimage",
            &status(false),
            &apps,
            &settings(),
            |_| false,
        );
        assert!(f.is_empty());
        let f = argocd_facets(
            "team-weebo",
            "other",
            &status(false),
            &apps,
            &settings(),
            |_| true,
        );
        assert!(f.is_empty());
    }

    /// RFC 0008 §4.2: `Degraded` → to do, `OutOfSync` → to watch.
    #[test]
    fn the_check_is_the_worst_application() {
        let facet = |name: &str, sync: &str, health: &str| Facet {
            source: Source::Argocd,
            name: name.into(),
            sync: Some(sync.into()),
            health: Some(health.into()),
            link: None,
        };
        for (sync, health, value) in [
            ("Synced", "Healthy", CheckValue::Ok),
            ("OutOfSync", "Healthy", CheckValue::Watch),
            ("Synced", "Degraded", CheckValue::Todo),
            ("OutOfSync", "Degraded", CheckValue::Todo),
            ("Synced", "Progressing", CheckValue::Unknown),
            ("Unknown", "Missing", CheckValue::Unknown),
        ] {
            let c = argocd_check(&[facet("a", sync, health)]).unwrap();
            assert_eq!(c.value, value, "{sync}/{health}");
        }
        let c = argocd_check(&[
            facet("a", "Synced", "Healthy"),
            facet("b", "OutOfSync", "Degraded"),
            facet("c", "OutOfSync", "Healthy"),
        ])
        .unwrap();
        assert_eq!(c.value, CheckValue::Todo);
        assert_eq!(c.reason, "Degraded");
        assert_eq!(c.message, "b is OutOfSync/Degraded");
        assert_eq!(argocd_check(&[]), None);
    }

    /// Threat T13: the facets and the message stay bounded, whatever the
    /// number of Applications.
    #[test]
    fn facets_and_message_are_bounded() {
        let apps: Vec<ApplicationView> = (0..40)
            .map(|i| {
                app(
                    &format!("app-{i:02}"),
                    "https://git.weebo.poc/batleforc-org/WeeboDevImage",
                    "Synced",
                    "Degraded",
                )
            })
            .collect();
        let f = argocd_facets(
            "team-weebo",
            "weebodevimage",
            &status(true),
            &apps,
            &settings(),
            |_| true,
        );
        assert_eq!(f.len(), MAX_FACETS);
        let c = argocd_check(&f).unwrap();
        assert!(c.message.ends_with("(and 24 more)"), "{}", c.message);
        assert!(c.message.len() < 1024);
    }
}
