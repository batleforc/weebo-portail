//! The Déploiement tab of a project (RFC 0008 phase 1): the Argo CD
//! Applications that deploy it (its facets, RFC 0007 §4.2) and the `argocd`
//! check drawn from them. Pure functions: the Applications come in.
//!
//! RFC 0017 phase 1: what each Application runs (the commit of its last
//! deployment), whether it is the head it follows, the compare link, and
//! the choice of the 32 facets kept. Phase 2: otherwise, the tag of an
//! image or of the chart of the project, found among its repository's tags.

use catalog_api::{
    Check, CheckValue, ComponentStatus, DeployState, DeployStateReason, DeployVia, DeployedVersion,
    Facet, FacetsOmitted, LABEL_COMPONENT, MAX_FACETS, MAX_NEWER_TAGS, Source, safe_link,
};
use semver::Version;

use crate::slug::{Slug, branch_ok, tag_ok};
use crate::{AppSource, ApplicationView, ArgocdSettings, brick, is_commit};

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

/// The `repo_key`s of the project's confirmed locations.
pub fn project_repos(status: &ComponentStatus) -> Vec<String> {
    status
        .locations
        .iter()
        .filter(|l| l.confirmed)
        .filter_map(|l| l.url.as_deref().and_then(repo_key))
        .collect()
}

/// RFC 0017 §4.2, path 1: the first source of `app` that reads one of the
/// project's repositories (`repos`, from [`project_repos`]).
pub fn project_source<'a>(app: &'a ApplicationView, repos: &[String]) -> Option<&'a AppSource> {
    app.sources
        .iter()
        .find(|s| repo_key(&s.repo_url).is_some_and(|k| repos.contains(&k)))
}

/// Every Application that deploys the project `namespace/name`, sorted by
/// name; [`select_facets`] bounds them (threat T13) once the check has
/// seen them all. An Application belongs to it by the URL of a
/// **confirmed** location, or by the label
/// `catalog.weebo.io/component: <namespace>.<name>` when its namespace may
/// say so (`label_allowed`: the team's own, or one without team).
///
/// RFC 0017: each carries the revision and date of its last deployment;
/// one without a source of the project is `NotComparable` here, the others
/// wait for the pass to read the head they follow.
pub fn argocd_facets(
    namespace: &str,
    name: &str,
    status: &ComponentStatus,
    apps: &[ApplicationView],
    settings: &ArgocdSettings,
    label_allowed: impl Fn(&str) -> bool,
) -> Vec<Facet> {
    let repos = project_repos(status);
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
            let source = project_source(a, &repos);
            Facet {
                source: Source::Argocd,
                name: a.name.clone(),
                sync: spec.sync,
                health: spec.health,
                link: spec.link,
                revision: source.and_then(|s| s.deployed.clone()),
                deployed_at: a.deployed_at.clone(),
                via: source.map(|_| DeployVia::Commit),
                state: source.is_none().then_some(DeployState::NotComparable),
                state_reason: source
                    .is_none()
                    .then_some(DeployStateReason::NoProjectSource),
                tracked_ref: None,
                pinned: false,
                compare_url: None,
                deployed: None,
                newer_tags: Vec::new(),
                mixed: false,
            }
        })
        .collect();
    facets.sort_by(|a, b| a.name.cmp(&b.name));
    facets.dedup_by(|a, b| a.name == b.name);
    facets
}

/// What a facet's `targetRevision` follows (RFC 0017 §4.2, « Ref suivie »).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Track {
    /// Empty or `HEAD`: the default branch, whose head is already read.
    Default,
    /// A full commit: pinned, compared with the default branch.
    Commit(String),
    /// A branch name `branch_ok` (or a tag: the forge answers `404`).
    Branch(String),
}

/// `None`: neither a commit nor a name that may enter a path (T9), so
/// never read: `NotComparable` (`RefInvalid`).
pub fn track(target_revision: &str) -> Option<Track> {
    match target_revision {
        "" | "HEAD" => Some(Track::Default),
        r if is_commit(r) => Some(Track::Commit(r.to_owned())),
        r if branch_ok(r) => Some(Track::Branch(r.to_owned())),
        _ => None,
    }
}

/// `UpToDate` only when Argo CD says `Synced` **and** the revision it
/// compared is the head of the tracked ref; otherwise `Behind`
/// (RFC 0017 §4.2, decision 5). The deployed revision is never compared:
/// an Application whose paths a commit does not touch stays up to date.
pub fn state(sync: Option<&str>, synced: Option<&str>, head: &str) -> DeployState {
    if sync == Some("Synced") && synced == Some(head) {
        DeployState::UpToDate
    } else {
        DeployState::Behind
    }
}

/// The three forges' compare pages (RFC 0017 §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeKind {
    Github,
    Forgejo,
    Gitlab,
}

/// The compare page `a...b` of `slug`, built, never called, from the
/// configured `web` base of the forge whose host is `host` (threat T5):
/// GitHub and Forgejo `…/compare/a...b`, GitLab `…/-/compare/a...b`.
/// `a` and `b` are a commit, a `branch_ok` name or a `tag_ok` tag, else no
/// link (a ref is never rewritten); a base with credentials, a query or
/// another host gives none either.
pub fn compare_url(
    kind: ForgeKind,
    web: &str,
    host: &str,
    slug: &Slug,
    a: &str,
    b: &str,
) -> Option<String> {
    let ref_ok = |r: &str| is_commit(r) || branch_ok(r) || tag_ok(r);
    if !ref_ok(a) || !ref_ok(b) {
        return None;
    }
    let base = safe_link(web.trim_end_matches('/'))?;
    let authority = base.strip_prefix("https://")?.split('/').next()?;
    if authority.contains('@')
        || base.contains(['?', '#', '%', '\\'])
        || base.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let found = authority.rsplit_once(':').map_or(authority, |(h, _)| h);
    if !found.eq_ignore_ascii_case(host) {
        return None;
    }
    // What `Url::path_segments_mut().push` gives for these characters: the
    // slug and refs hold `[A-Za-z0-9._-]` and `/`, and only `/` is escaped,
    // so a branch stays one segment.
    let segment = |r: &str| r.replace('/', "%2F");
    let dash = if kind == ForgeKind::Gitlab { "/-" } else { "" };
    let url = format!(
        "{base}/{}/{}{dash}/compare/{}...{}",
        slug.owner(),
        slug.repo(),
        segment(a),
        segment(b)
    );
    (url.len() <= 2048).then_some(url)
}

/// RFC 0017 §6.2: the first page of a repository's tags, reduced to
/// `(tag, commit)` as the forge lists them (names `tag_ok` only).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagPage {
    pub tags: Vec<(String, String)>,
    /// The forge's page bound was reached, or the list was too large to
    /// read (2 MiB): a tag may lie beyond it (decision 10).
    pub full: bool,
}

/// A tag as a version (decision 12): `1.2.3` or `v1.2.3`, prerelease
/// allowed, within the tag grammar; `latest`, `main` are none.
pub fn version_of(tag: &str) -> Option<Version> {
    if !tag_ok(tag) {
        return None;
    }
    Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

/// `name` and `tag` of `name:tag` or `name:tag@sha256:…`; an image by
/// digest only has none (a `:port` of the registry is no tag).
fn image_tag(image: &str) -> Option<(&str, &str)> {
    let image = image.split('@').next()?;
    let (name, tag) = image.rsplit_once(':')?;
    (!tag.contains('/')).then_some((name, tag))
}

/// One version a path-2 Application runs: an image's tag or its chart's
/// version, semver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artefact {
    pub tag: String,
    pub via: DeployVia,
}

/// RFC 0017 §4.2, path 2: the Helm source (its chart, at the version of
/// the last deployment) then each image `name:tag`, kept when the last
/// segment of the name is one of `names` (the repository, the project,
/// the descriptor's `metadata.name`: decision 9, ignoring case as image
/// names are lower case) and the tag a version. None named after the
/// project: `NoProjectSource`; named, never semver: `NotSemver`.
pub fn artefacts(
    app: &ApplicationView,
    names: &[String],
) -> Result<Vec<Artefact>, DeployStateReason> {
    let ours = |name: &str| {
        let last = name.rsplit('/').next().unwrap_or(name);
        names.iter().any(|n| n.eq_ignore_ascii_case(last))
    };
    let charts = app.sources.iter().filter_map(|s| {
        Some((
            s.chart.as_deref()?,
            s.chart_version.as_deref()?,
            DeployVia::Chart,
        ))
    });
    let images = app
        .images
        .iter()
        .filter_map(|i| image_tag(i).map(|(n, t)| (n, t, DeployVia::Image)));
    let mine: Vec<(&str, &str, DeployVia)> = charts.chain(images).filter(|c| ours(c.0)).collect();
    if mine.is_empty() {
        return Err(DeployStateReason::NoProjectSource);
    }
    let found: Vec<Artefact> = mine
        .into_iter()
        .filter(|c| version_of(c.1).is_some())
        .map(|(_, tag, via)| Artefact {
            tag: tag.to_owned(),
            via,
        })
        .collect();
    if found.is_empty() {
        Err(DeployStateReason::NotSemver)
    } else {
        Ok(found)
    }
}

/// What path 2 finds in the page of tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByTag {
    pub deployed: DeployedVersion,
    pub via: DeployVia,
    pub state: DeployState,
    pub newer_tags: Vec<String>,
    pub mixed: bool,
}

/// RFC 0017 §4.2, path 2: each artefact looked up as `tag`, then `v<tag>`,
/// in `page`; the highest found is deployed (the chart before an image of
/// the same version), `mixed` when the artefacts say several versions.
/// Behind when a **stable** tag of the page is higher (prereleases never
/// count), its tags in `newerTags`, highest first. None found:
/// `TagNotFound`.
pub fn by_tag(found: &[Artefact], page: &TagPage) -> Result<ByTag, DeployStateReason> {
    let lookup = |t: &str| page.tags.iter().find(|(name, _)| name == t);
    let mut hits: Vec<(Version, &(String, String), DeployVia)> = found
        .iter()
        .filter_map(|a| {
            let hit = lookup(&a.tag).or_else(|| lookup(&format!("v{}", a.tag)))?;
            Some((version_of(&hit.0)?, hit, a.via))
        })
        .collect();
    // Stable: of one version, the first artefact (the chart) is kept.
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    let (version, (tag, commit), via) = hits.first().ok_or(DeployStateReason::TagNotFound)?;
    let mut versions: Vec<Version> = found.iter().filter_map(|a| version_of(&a.tag)).collect();
    versions.sort();
    versions.dedup();
    let mut newer: Vec<(Version, &String)> = page
        .tags
        .iter()
        .filter_map(|(t, _)| {
            version_of(t)
                .filter(|v| v.pre.is_empty() && v > version)
                .map(|v| (v, t))
        })
        .collect();
    newer.sort_by(|a, b| b.0.cmp(&a.0));
    newer.dedup_by(|a, b| a.0 == b.0);
    Ok(ByTag {
        deployed: DeployedVersion {
            tag: Some(tag.clone()),
            commit: is_commit(commit).then(|| commit.clone()),
        },
        via: *via,
        state: if newer.is_empty() {
            DeployState::UpToDate
        } else {
            DeployState::Behind
        },
        newer_tags: newer
            .into_iter()
            .take(MAX_NEWER_TAGS)
            .map(|(_, t)| t.clone())
            .collect(),
        mixed: versions.len() > 1,
    })
}

/// The rank of a facet's state in the choice of the 32: behind first, up
/// to date last; an object's facet has none.
fn state_rank(f: &Facet) -> u8 {
    match f.state {
        Some(DeployState::Behind) => 0,
        Some(DeployState::Unknown) => 1,
        Some(DeployState::NotComparable) => 2,
        Some(DeployState::UpToDate) => 3,
        None => 4,
    }
}

/// An Application's or an object's value, as its own check judges it.
fn facet_value(f: &Facet) -> CheckValue {
    if f.source == Source::Argocd {
        value_of(f)
    } else {
        crate::objects::value_of(f)
    }
}

/// RFC 0017 §4.2, « Choix des 32 facettes »: a total order (`value_of`,
/// then the state, then the name), the first 32 kept, object facets
/// included, shown by name; what is left out is counted, and among it the
/// Applications `Ok` and up to date. The checks are computed before, on
/// every facet: they never depend on this choice.
pub fn select_facets(mut facets: Vec<Facet>) -> (Vec<Facet>, Option<FacetsOmitted>) {
    facets.sort_by(|a, b| {
        facet_value(a)
            .cmp(&facet_value(b))
            .then_with(|| state_rank(a).cmp(&state_rank(b)))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.source.cmp(&b.source))
    });
    let left: Vec<Facet> = facets.split_off(facets.len().min(MAX_FACETS));
    facets.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.source.cmp(&b.source)));
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let omitted = (!left.is_empty()).then(|| FacetsOmitted {
        total: count(left.len()),
        up_to_date: count(
            left.iter()
                .filter(|f| {
                    f.source == Source::Argocd
                        && value_of(f) == CheckValue::Ok
                        && f.state == Some(DeployState::UpToDate)
                })
                .count(),
        ),
    });
    (facets, omitted)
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
            sources: vec![AppSource {
                repo_url: repo.into(),
                target_revision: "main".into(),
                deployed: Some(C1.into()),
                synced: Some(C2.into()),
                ..AppSource::default()
            }],
            deployed_at: Some("2026-12-03T10:52:10Z".into()),
            images: Vec::new(),
        }
    }

    const C1: &str = "5129c0cf5129c0cf5129c0cf5129c0cf5129c0cf";
    const C2: &str = "c344ff9ac344ff9ac344ff9ac344ff9ac344ff9a";

    fn facet(name: &str, sync: &str, health: &str) -> Facet {
        Facet {
            source: Source::Argocd,
            name: name.into(),
            sync: Some(sync.into()),
            health: Some(health.into()),
            link: None,
            revision: None,
            deployed_at: None,
            via: None,
            state: None,
            state_reason: None,
            tracked_ref: None,
            pinned: false,
            compare_url: None,
            deployed: None,
            newer_tags: Vec::new(),
            mixed: false,
        }
    }

    fn with_state(mut f: Facet, state: DeployState) -> Facet {
        f.state = Some(state);
        f
    }

    /// RFC 0017 §4.2: the version is the last deployment's, the source of
    /// the project gives it; an Application without one is not comparable.
    #[test]
    fn a_facet_shows_the_deployed_commit_of_the_project_source() {
        let mut foreign = app(
            "foreign",
            "https://github.com/argoproj/argo-helm",
            "Synced",
            "Healthy",
        );
        foreign
            .labels
            .insert(LABEL_COMPONENT.into(), "team-weebo.weebodevimage".into());
        let apps = [
            app(
                "image",
                "https://git.weebo.poc/batleforc-org/WeeboDevImage.git",
                "Synced",
                "Healthy",
            ),
            foreign,
        ];
        let f = argocd_facets(
            "team-weebo",
            "weebodevimage",
            &status(true),
            &apps,
            &settings(),
            |_| true,
        );
        assert_eq!(f[0].name, "foreign");
        assert_eq!(f[0].state, Some(DeployState::NotComparable));
        assert_eq!(f[0].state_reason, Some(DeployStateReason::NoProjectSource));
        assert_eq!((f[0].revision.as_deref(), f[0].via), (None, None));
        assert_eq!(f[1].name, "image");
        assert_eq!(f[1].revision.as_deref(), Some(C1), "history, never sync");
        assert_eq!(f[1].via, Some(DeployVia::Commit));
        assert_eq!(f[1].deployed_at.as_deref(), Some("2026-12-03T10:52:10Z"));
        assert_eq!(f[1].state, None, "the pass judges it with the forge");
    }

    #[test]
    fn a_tracked_ref_is_a_commit_or_a_branch_name() {
        assert_eq!(track(""), Some(Track::Default));
        assert_eq!(track("HEAD"), Some(Track::Default));
        assert_eq!(track(C1), Some(Track::Commit(C1.into())));
        assert_eq!(
            track(&"ab".repeat(32)),
            Some(Track::Commit("ab".repeat(32)))
        );
        assert_eq!(track("develop"), Some(Track::Branch("develop".into())));
        assert_eq!(track("v2.1.0"), Some(Track::Branch("v2.1.0".into())));
        // Short or upper-case hex is a name, read as a branch (or a tag).
        assert_eq!(track("5129c0c"), Some(Track::Branch("5129c0c".into())));
        for bad in ["../x", "a b", "%2e%2e/x", "/main", "a?b", "a..b"] {
            assert_eq!(track(bad), None, "{bad}");
        }
    }

    /// RFC 0017 §4.2, decision 5: `Synced` and the compared revision at
    /// the head; a newer history entry or the deployed commit play no part.
    #[test]
    fn the_state_comes_from_sync_status_and_sync_revision() {
        assert_eq!(state(Some("Synced"), Some(C1), C1), DeployState::UpToDate);
        assert_eq!(state(Some("OutOfSync"), Some(C1), C1), DeployState::Behind);
        assert_eq!(state(Some("Synced"), Some(C2), C1), DeployState::Behind);
        assert_eq!(state(Some("Synced"), None, C1), DeployState::Behind);
        assert_eq!(state(None, Some(C1), C1), DeployState::Behind);
    }

    /// The three forges' pages, from the configured base.
    #[test]
    fn compare_urls_of_the_three_forges() {
        let slug = Slug::parse("batleforc/weebo-si").unwrap();
        assert_eq!(
            compare_url(
                ForgeKind::Forgejo,
                "https://git.batleforc.fr/",
                "git.batleforc.fr",
                &slug,
                C1,
                "develop"
            )
            .as_deref(),
            Some(&*format!(
                "https://git.batleforc.fr/batleforc/weebo-si/compare/{C1}...develop"
            ))
        );
        assert_eq!(
            compare_url(
                ForgeKind::Github,
                "https://github.com",
                "github.com",
                &slug,
                C1,
                "main"
            )
            .as_deref(),
            Some(&*format!(
                "https://github.com/batleforc/weebo-si/compare/{C1}...main"
            ))
        );
        assert_eq!(
            compare_url(
                ForgeKind::Gitlab,
                "https://gitlab.example/sub",
                "gitlab.example",
                &slug,
                C1,
                C2
            )
            .as_deref(),
            Some(&*format!(
                "https://gitlab.example/sub/batleforc/weebo-si/-/compare/{C1}...{C2}"
            ))
        );
    }

    /// Threat T5: the link never leaves the configured forge, never carries
    /// credentials, and a branch with `/` stays one encoded segment.
    #[test]
    fn compare_url_never_leaves_the_forge() {
        let slug = Slug::parse("batleforc/weebo-si").unwrap();
        let url = |web: &str, a: &str, b: &str| {
            compare_url(ForgeKind::Forgejo, web, "git.batleforc.fr", &slug, a, b)
        };
        // A base on another host than the forge's.
        assert_eq!(url("https://evil.example", C1, "develop"), None);
        assert_eq!(
            url("https://git.batleforc.fr.evil.example", C1, "main"),
            None
        );
        // Credentials, a query, a fragment, not https.
        for web in [
            "https://user:pw@git.batleforc.fr",
            "https://evil.example@git.batleforc.fr",
            "https://git.batleforc.fr?x=1",
            "https://git.batleforc.fr#x",
            "http://git.batleforc.fr",
            "https://git.batleforc.fr/%2e%2e",
        ] {
            assert_eq!(url(web, C1, "main"), None, "{web}");
        }
        // A branch with `/`: one segment, on the forge.
        let u = url("https://git.batleforc.fr", C1, "release/1.0").unwrap();
        assert_eq!(
            u,
            format!("https://git.batleforc.fr/batleforc/weebo-si/compare/{C1}...release%2F1.0")
        );
        // A ref that is neither a commit nor a branch name: no link.
        for bad in ["../../evil", "a b", "x?y=1", "@evil.example", "a..b"] {
            assert_eq!(url("https://git.batleforc.fr", C1, bad), None, "{bad}");
            assert_eq!(url("https://git.batleforc.fr", bad, "main"), None, "{bad}");
        }
        // A port on the configured base is kept, the host still compared.
        assert!(url("https://git.batleforc.fr:8443", C1, "main").is_some());
    }

    /// RFC 0017 §4.2: value, then state, then name; 32 kept, objects
    /// included, shown by name; the rest counted.
    #[test]
    fn select_facets_keeps_a_total_order_and_counts_the_rest() {
        let mut facets: Vec<Facet> = (0..30)
            .map(|i| {
                with_state(
                    facet(&format!("ok-{i:02}"), "Synced", "Healthy"),
                    DeployState::UpToDate,
                )
            })
            .collect();
        facets.push(with_state(
            facet("z-behind", "Synced", "Healthy"),
            DeployState::Behind,
        ));
        facets.push(with_state(
            facet("z-unknown", "Synced", "Healthy"),
            DeployState::Unknown,
        ));
        facets.push(with_state(
            facet("z-nc", "Synced", "Healthy"),
            DeployState::NotComparable,
        ));
        facets.push(facet("z-degraded", "Synced", "Degraded"));
        facets.push(Facet {
            source: Source::Angos,
            sync: None,
            ..facet("a-object", "", "Failed")
        });
        facets.push(Facet {
            source: Source::Authentik,
            sync: None,
            ..facet("b-object", "", "Ready")
        });
        let (kept, omitted) = select_facets(facets.clone());
        assert_eq!(kept.len(), MAX_FACETS);
        let names: Vec<&str> = kept.iter().map(|f| f.name.as_str()).collect();
        // Failed object and degraded Application first; behind, unknown,
        // not comparable before the up-to-date ones; the object kept.
        for n in ["a-object", "z-degraded", "z-behind", "z-unknown", "z-nc"] {
            assert!(names.contains(&n), "{n} kept: {names:?}");
        }
        assert!(!names.contains(&"b-object"), "a Ready object comes last");
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted, "shown by name");
        assert_eq!(
            omitted,
            Some(FacetsOmitted {
                total: 4,
                up_to_date: 3
            })
        );
        // The same set in any order: the same choice.
        facets.reverse();
        assert_eq!(select_facets(facets).0, kept);
        // Nothing left out: no count.
        assert_eq!(select_facets(vec![facet("a", "Synced", "Healthy")]).1, None);
    }

    /// The `argocd` check reads every Application, before the choice: the
    /// same check whatever the 32 kept.
    #[test]
    fn the_argocd_check_is_the_same_whatever_the_selection() {
        let mut facets: Vec<Facet> = (0..40)
            .map(|i| {
                with_state(
                    facet(&format!("app-{i:02}"), "Synced", "Healthy"),
                    DeployState::Behind,
                )
            })
            .collect();
        facets.push(facet("zz-degraded", "Synced", "Degraded"));
        let all = argocd_check(&facets);
        let (kept, _) = select_facets(facets.clone());
        // The degraded one is kept first, and the check is the same
        // whether it is computed on everything or in another order.
        assert!(kept.iter().any(|f| f.name == "zz-degraded"));
        facets.reverse();
        assert_eq!(argocd_check(&facets), all);
        assert_eq!(all.map(|c| c.value), Some(CheckValue::Todo));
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
        // RFC 0017: the check sees all 40, the status keeps 32.
        assert_eq!(f.len(), 40);
        let c = argocd_check(&f).unwrap();
        assert!(c.message.ends_with("(and 32 more)"), "{}", c.message);
        assert!(c.message.len() < 1024);
        let (kept, omitted) = select_facets(f);
        assert_eq!(kept.len(), MAX_FACETS);
        assert_eq!(omitted.map(|o| o.total), Some(8));
    }

    const T1: &str = "1111111111111111111111111111111111111111";
    const T2: &str = "2222222222222222222222222222222222222222";

    fn names() -> Vec<String> {
        vec!["weebo-portail".into()]
    }

    /// An Application by the chart of the project at `version`, with
    /// `images`.
    fn by_chart(version: &str, images: &[&str]) -> ApplicationView {
        let mut a = app(
            "weebo-portail",
            "ghcr.io/batleforc/charts",
            "OutOfSync",
            "Healthy",
        );
        a.sources = vec![AppSource {
            repo_url: "ghcr.io/batleforc/charts".into(),
            target_revision: "0.4.0".into(),
            chart: Some("weebo-portail".into()),
            chart_version: Some(version.into()),
            ..AppSource::default()
        }];
        a.images = images.iter().map(|i| (*i).to_owned()).collect();
        a
    }

    /// The real repository's first page (§6.P.0): newest first.
    fn page() -> TagPage {
        TagPage {
            tags: ["v0.7.0", "v0.6.0", "v0.5.0", "v0.4.0", "v0.3.0", "v0.2.0"]
                .iter()
                .enumerate()
                .map(|(i, t)| ((*t).to_owned(), if i % 2 == 0 { T1 } else { T2 }.to_owned()))
                .collect(),
            full: false,
        }
    }

    /// §6.P.0: weebo-portail runs chart `0.3.0` (history's, not spec's
    /// `0.4.0`), its image too, the repository tags `v…`: « v0.3.0
    /// (chart), en retard : 4 versions plus récentes ».
    #[test]
    fn the_chart_of_the_project_is_found_as_v_tag() {
        let a = by_chart(
            "0.3.0",
            &[
                "ghcr.io/batleforc/weebo-portail:0.3.0",
                "ghcr.io/batleforc/weebo-portail-operator:0.3.0",
            ],
        );
        let found = artefacts(&a, &names()).unwrap();
        assert_eq!(
            found.len(),
            2,
            "the operator's image is not named after the project"
        );
        let b = by_tag(&found, &page()).unwrap();
        assert_eq!(b.deployed.tag.as_deref(), Some("v0.3.0"));
        assert_eq!(b.deployed.commit.as_deref(), Some(T1));
        assert_eq!(b.via, DeployVia::Chart, "the chart first, same version");
        assert_eq!(b.state, DeployState::Behind);
        assert_eq!(b.newer_tags, ["v0.7.0", "v0.6.0", "v0.5.0", "v0.4.0"]);
        assert!(!b.mixed);
    }

    /// An image alone; its tag as written found first, then `v<tag>`.
    #[test]
    fn an_image_tag_is_found_as_written_then_with_v() {
        let mut a = by_chart("0.0.0", &["registry.example:5000/team/weebo-portail:0.7.0"]);
        a.sources.clear();
        let found = artefacts(&a, &names()).unwrap();
        let b = by_tag(&found, &page()).unwrap();
        assert_eq!(
            (b.deployed.tag.as_deref(), b.via),
            (Some("v0.7.0"), DeployVia::Image)
        );
        assert_eq!((b.state, b.newer_tags.len()), (DeployState::UpToDate, 0));
        let mut p = page();
        p.tags.push(("0.7.0".into(), T2.into()));
        let b = by_tag(&found, &p).unwrap();
        assert_eq!(
            b.deployed.tag.as_deref(),
            Some("0.7.0"),
            "`tag` before `v<tag>`"
        );
        assert_eq!(b.deployed.commit.as_deref(), Some(T2));
    }

    /// Decision 9: the last segment of the name, the repository's, the
    /// project's or the descriptor's; anything else is not the project's.
    #[test]
    fn foreign_names_digests_and_latest_are_no_artefacts() {
        let only = |images: &[&str]| {
            let mut a = by_chart("0.0.0", images);
            a.sources.clear();
            artefacts(&a, &names())
        };
        // Another project's image, a prefix, a digest only: not ours.
        for foreign in [
            "ghcr.io/other/redis:7.2.0",
            "ghcr.io/weebo-portail/redis:7.2.0",
            "ghcr.io/x/weebo-portail-operator:0.3.0",
            "ghcr.io/batleforc/weebo-portail@sha256:050db5e4c3b2a1908f7e6d5c4b3a29180f7e6d5c4b3a29180f7e6d5c4b3a2918",
            "registry.example:5000/weebo-portail",
        ] {
            assert_eq!(
                only(&[foreign]),
                Err(DeployStateReason::NoProjectSource),
                "{foreign}"
            );
        }
        // Ours, never a version.
        assert_eq!(
            only(&[
                "ghcr.io/batleforc/weebo-portail:latest",
                "ghcr.io/batleforc/weebo-portail:main"
            ]),
            Err(DeployStateReason::NotSemver)
        );
        // `latest` beside a version is ignored; a tag with a digest keeps its tag.
        let found = only(&[
            "ghcr.io/batleforc/weebo-portail:latest",
            "ghcr.io/batleforc/Weebo-Portail:0.6.0@sha256:050db5e4",
        ])
        .unwrap();
        assert_eq!(
            found,
            [Artefact {
                tag: "0.6.0".into(),
                via: DeployVia::Image
            }]
        );
        // The descriptor's or the repository's name counts the same.
        let mut a = by_chart("0.0.0", &["ghcr.io/x/portal:0.6.0"]);
        a.sources.clear();
        assert!(artefacts(&a, &["weebo-portail".into(), "portal".into()]).is_ok());
    }

    /// T4: an image of another project with the same tag as the project's
    /// is never taken for the project's deployment.
    #[test]
    fn foreign_image_with_same_tag_is_not_deployed() {
        let mut a = by_chart("0.0.0", &["ghcr.io/evil/other:0.7.0"]);
        a.sources.clear();
        assert_eq!(
            artefacts(&a, &names()),
            Err(DeployStateReason::NoProjectSource)
        );
        // A foreign chart at the newest version neither.
        let mut a = by_chart("0.7.0", &[]);
        a.sources[0].chart = Some("redis".into());
        assert_eq!(
            artefacts(&a, &names()),
            Err(DeployStateReason::NoProjectSource)
        );
    }

    /// Decision 12: a prerelease may be deployed, never counts as newer.
    #[test]
    fn a_prerelease_is_never_newer() {
        let mut p = page();
        p.tags.insert(0, ("v0.8.0-rc.1".into(), T1.into()));
        let found = artefacts(&by_chart("0.7.0", &[]), &names()).unwrap();
        let b = by_tag(&found, &p).unwrap();
        assert_eq!((b.state, b.newer_tags.len()), (DeployState::UpToDate, 0));
        let found = artefacts(&by_chart("0.8.0-rc.1", &[]), &names()).unwrap();
        assert_eq!(
            by_tag(&found, &p).unwrap().deployed.tag.as_deref(),
            Some("v0.8.0-rc.1")
        );
        // A deployed prerelease is behind its release.
        p.tags.push(("v0.8.0".into(), T2.into()));
        let b = by_tag(&found, &p).unwrap();
        assert_eq!(b.newer_tags, ["v0.8.0"]);
    }

    /// Several versions in one Application: the highest, `mixed`.
    #[test]
    fn several_versions_are_mixed_and_the_highest_is_shown() {
        let found = artefacts(
            &by_chart("0.5.0", &["ghcr.io/batleforc/weebo-portail:v0.6.0"]),
            &names(),
        )
        .unwrap();
        let b = by_tag(&found, &page()).unwrap();
        assert_eq!(
            (b.deployed.tag.as_deref(), b.via),
            (Some("v0.6.0"), DeployVia::Image)
        );
        assert!(b.mixed);
        assert_eq!(b.newer_tags, ["v0.7.0"]);
        // `0.6.0` and `v0.6.0` are one version.
        let found = artefacts(
            &by_chart("0.6.0", &["ghcr.io/batleforc/weebo-portail:v0.6.0"]),
            &names(),
        )
        .unwrap();
        assert!(!by_tag(&found, &page()).unwrap().mixed);
    }

    /// Decision 10: a tag beyond the first page is not found.
    #[test]
    fn a_tag_absent_from_the_page_is_not_found() {
        let found = artefacts(&by_chart("0.1.0", &[]), &names()).unwrap();
        assert_eq!(by_tag(&found, &page()), Err(DeployStateReason::TagNotFound));
        assert_eq!(
            by_tag(&found, &TagPage::default()),
            Err(DeployStateReason::TagNotFound)
        );
    }

    #[test]
    fn versions_are_semver_tags_of_the_grammar() {
        for ok in ["1.2.3", "v1.2.3", "v0.8.0-rc.1", "10.0.0-alpha"] {
            assert!(version_of(ok).is_some(), "{ok}");
        }
        for bad in [
            "latest",
            "main",
            "v1.2",
            "1.2.3+build",
            "V1.2.3",
            "vv1.2.3",
            "",
            "%2e%2e",
        ] {
            assert!(version_of(bad).is_none(), "{bad}");
        }
        assert!(version_of(&format!("1.2.3-{}", "a".repeat(130))).is_none());
    }

    /// T9 (tags): a tag that could move a path is never a version, never
    /// deployed and never in a compare link.
    #[test]
    fn encoded_dot_tag_never_reads_another_repo() {
        let slug = Slug::parse("batleforc/weebo-portail").unwrap();
        assert!(!tag_ok(".x") && !tag_ok("a/b") && !tag_ok(&"a".repeat(129)));
        for bad in ["%2e%2e%2fother", "../other", "v1.0.0/../x", "a?b"] {
            assert!(!tag_ok(bad), "{bad}");
            assert_eq!(
                compare_url(
                    ForgeKind::Github,
                    "https://github.com",
                    "github.com",
                    &slug,
                    bad,
                    "main"
                ),
                None,
                "{bad}"
            );
        }
        let page = TagPage {
            tags: vec![("%2e%2e%2fother".into(), T1.into())],
            full: false,
        };
        let mut a = by_chart("0.0.0", &["ghcr.io/x/weebo-portail:%2e%2e%2fother"]);
        a.sources.clear();
        assert_eq!(artefacts(&a, &names()), Err(DeployStateReason::NotSemver));
        assert_eq!(
            by_tag(
                &[Artefact {
                    tag: "%2e%2e%2fother".into(),
                    via: DeployVia::Image
                }],
                &page
            ),
            Err(DeployStateReason::TagNotFound)
        );
        // A tag of the grammar: one segment of the compare page.
        assert_eq!(
            compare_url(
                ForgeKind::Github,
                "https://github.com",
                "github.com",
                &slug,
                "v0.3.0",
                "main"
            )
            .as_deref(),
            Some("https://github.com/batleforc/weebo-portail/compare/v0.3.0...main")
        );
    }
}
