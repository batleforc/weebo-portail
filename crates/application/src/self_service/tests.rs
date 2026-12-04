use std::sync::Mutex;

use crate::components::TreeAnswer;
use catalog_domain::build::StatusBody;
use catalog_domain::component::RepoMeta;
use catalog_domain::interfaces::RepoPath;
use serde_json::json;

use super::*;
use crate::components::{BranchHead, FileRead, ForgeFailure};

type Written = BTreeMap<String, (SelfServiceOfferSpec, Option<SelfServiceOfferStatus>)>;

#[derive(Default)]
struct Fake {
    teams: Option<Vec<String>>,
    projects: Option<Vec<AppProjectView>>,
    crd: Option<Option<CrdView>>,
    policies: Option<Option<Vec<Value>>>,
    written: Mutex<Written>,
    writes: Mutex<usize>,
}

impl OfferStore for &Fake {
    async fn teams(&self) -> Result<Vec<String>, PortError> {
        self.teams.clone().ok_or_else(|| PortError("teams".into()))
    }
    async fn app_projects(&self) -> Result<Vec<AppProjectView>, PortError> {
        self.projects.clone().ok_or_else(|| PortError("403".into()))
    }
    async fn crd(&self, _: &OfferKind) -> Result<Option<CrdView>, PortError> {
        self.crd.clone().ok_or_else(|| PortError("500".into()))
    }
    async fn policies(&self, _: &OfferKind) -> Result<Option<Vec<Value>>, PortError> {
        self.policies.clone().ok_or_else(|| PortError("403".into()))
    }
    async fn offers(&self) -> Result<Written, PortError> {
        Ok(self.written.lock().unwrap().clone())
    }
    async fn write(
        &self,
        spec: &SelfServiceOfferSpec,
        status: &SelfServiceOfferStatus,
    ) -> Result<(), PortError> {
        let mut n = self.writes.lock().unwrap();
        *n = n.saturating_add(1);
        drop(n);
        self.written
            .lock()
            .unwrap()
            .insert(spec.id.clone(), (spec.clone(), Some(status.clone())));
        Ok(())
    }
    async fn delete(&self, name: &str) -> Result<(), PortError> {
        self.written.lock().unwrap().remove(name);
        Ok(())
    }
}

/// `weebo/platform` protected, `mobile/platform` not, any other: no answer.
struct Repos(Mutex<Vec<String>>);

impl Forge for &Repos {
    async fn repo(&self, _: &Slug) -> Result<RepoMeta, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn descriptor(&self, _: &Slug, _: &str) -> Result<FileRead, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn head(&self, slug: &Slug, branch: &str) -> Result<BranchHead, ForgeFailure> {
        self.0.lock().unwrap().push(format!("{slug}@{branch}"));
        let protected = match slug.owner() {
            "weebo" => true,
            "mobile" => false,
            _ => return Err(ForgeFailure::Unreachable("HTTP 404".into())),
        };
        Ok(BranchHead {
            commit: "a1".into(),
            protected: Some(protected),
        })
    }
    async fn tech_file(&self, _: &Slug, _: &str, _: &RepoPath) -> Result<FileRead, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn tree(&self, _: &Slug, _: &str) -> Result<TreeAnswer, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn commit_statuses(&self, _: &Slug, _: &str) -> Result<Vec<StatusBody>, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn repo_file(&self, _: &Slug, _: &str, _: &RepoPath) -> Result<FileRead, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn tags(&self, _: &Slug) -> Result<crate::components::TagPage, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
    async fn release(&self, _: &Slug, _: &str) -> Result<Option<String>, ForgeFailure> {
        Err(ForgeFailure::Forbidden)
    }
}

fn component() -> SelfServiceOfferSpec {
    serde_json::from_value(json!({
        "id": "component", "title": "Déclarer un projet",
        "kind": { "group": "catalog.weebo.io", "version": "v1alpha1", "kind": "Component" },
        "file": "selfservice-component-{name}.yaml",
        "fields": [
            { "path": "metadata.name", "label": "Nom", "type": "dns-label", "required": true },
            { "path": "spec.locations[0].slug", "label": "Dépôt", "type": "slug", "required": true }
        ]
    }))
    .unwrap()
}

fn project(team: &str) -> AppProjectView {
    AppProjectView {
        name: format!("team-{team}"),
        whitelist: vec![("catalog.weebo.io".into(), "Component".into())],
        blacklist: vec![],
    }
}

fn world() -> Fake {
    Fake {
        teams: Some(vec!["weebo".into(), "mobile".into(), "ops".into()]),
        projects: Some(vec![project("weebo"), project("mobile")]),
        crd: Some(Some(CrdView {
            version_key: "v1alpha1/1".into(),
            schema: json!({ "type": "object" }),
        })),
        policies: Some(None),
        ..Fake::default()
    }
}

fn now(m: u32) -> Timestamp {
    format!("2026-11-29T21:{m:02}:00Z").parse().unwrap()
}

fn pass<'a>(
    f: &'a Fake,
    repos: &'a Repos,
    offers: Vec<SelfServiceOfferSpec>,
) -> OffersPass<&'a Fake, &'a Repos> {
    OffersPass::new(
        f,
        offers,
        true,
        Some(TeamRepos {
            client: repos,
            template: "{team}/platform".into(),
            branch: "main".into(),
        }),
    )
}

fn status(f: &Fake, id: &str) -> SelfServiceOfferStatus {
    f.written.lock().unwrap()[id].1.clone().unwrap()
}

/// V4: written once with the schema and the teams, then only on change;
/// the beat each time; one branch call per team, never a protection call.
#[tokio::test]
async fn written_on_change_only_with_schema_teams_and_protection() {
    let f = world();
    let repos = Repos(Mutex::default());
    let r = pass(&f, &repos, vec![component()]).run(now(0)).await;
    assert!(r.beat && r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!((r.writes, r.open, r.closed), (1, 2, 1));
    let s = status(&f, "component");
    assert_eq!(s.crd_version.as_deref(), Some("v1alpha1/1"));
    assert_eq!(s.observed_at.as_deref(), Some("2026-11-29T21:00:00Z"));
    assert_eq!((s.open, s.closed), (2, 1));
    let row = |t: &str| s.teams.iter().find(|x| x.team == t).unwrap().clone();
    assert_eq!(
        (row("weebo").open, row("weebo").team_repo.protected),
        (true, Some(true))
    );
    assert_eq!(row("mobile").team_repo.protected, Some(false));
    assert_eq!(
        (row("ops").open, row("ops").reason.as_str()),
        (false, reason::NOT_IN_APP_PROJECT)
    );
    assert_eq!(row("ops").team_repo.protected, None);
    assert_eq!(
        *repos.0.lock().unwrap(),
        [
            "mobile/platform@main",
            "ops/platform@main",
            "weebo/platform@main"
        ]
    );

    let r = pass(&f, &repos, vec![component()]).run(now(10)).await;
    assert_eq!((r.beat, r.writes), (true, 0));
    assert_eq!(
        status(&f, "component").observed_at.as_deref(),
        Some("2026-11-29T21:00:00Z")
    );
}

/// §4.3 at the operator: an offer that breaks a rule is published closed,
/// `Ready=False` `InvalidOffer`, without teams.
#[tokio::test]
async fn an_invalid_offer_is_published_not_ready() {
    let f = world();
    let repos = Repos(Mutex::default());
    let mut bad = component();
    bad.id = "owner".into();
    bad.fields[1].path = "spec.ownerRef.name".into();
    let r = pass(&f, &repos, vec![component(), bad]).run(now(0)).await;
    assert_eq!(r.writes, 2);
    let s = status(&f, "owner");
    let c = &s.conditions[0];
    assert_eq!(
        (c.status.as_str(), c.reason.as_str()),
        ("False", reason::INVALID_OFFER)
    );
    assert!(s.teams.is_empty() && s.schema.is_none());
}

/// RFC 0010 §10.2: unreadable AppProjects or policy → `Unknown`, closed;
/// an absent policy CRD is « no policy »; an absent target CRD `CrdMissing`.
#[tokio::test]
async fn unreadable_reads_close_with_unknown() {
    let repos = Repos(Mutex::default());
    let mut with_policy = component();
    with_policy.policy = Some(OfferKind {
        group: "forgejo.weebo.io".into(),
        version: "v1alpha1".into(),
        kind: "ForgejoNamespacePolicy".into(),
        plural: None,
    });
    let reasons = |f: &Fake| -> Vec<String> {
        // mobile and weebo, which have an AppProject (ops has none).
        status(f, "component")
            .teams
            .iter()
            .filter(|t| t.team != "ops")
            .map(|t| t.reason.clone())
            .collect()
    };

    let f = Fake {
        projects: None,
        ..world()
    };
    let r = pass(&f, &repos, vec![component()]).run(now(0)).await;
    assert!(!r.beat);
    assert_eq!(reasons(&f), [reason::UNKNOWN; 2]);

    let f = Fake {
        policies: None,
        ..world()
    };
    pass(&f, &repos, vec![with_policy.clone()])
        .run(now(0))
        .await;
    assert_eq!(reasons(&f), [reason::UNKNOWN, reason::UNKNOWN]);

    let f = world();
    pass(&f, &repos, vec![with_policy.clone()])
        .run(now(0))
        .await;
    assert_eq!(
        reasons(&f),
        [reason::OPEN, reason::OPEN],
        "policy CRD absent: no policy"
    );

    let f = Fake {
        crd: Some(None),
        ..world()
    };
    pass(&f, &repos, vec![component()]).run(now(0)).await;
    assert_eq!(reasons(&f), [reason::CRD_MISSING, reason::CRD_MISSING]);
    assert!(status(&f, "component").schema.is_none());
}

/// Teams unread: nothing written nor swept, no beat. Off: every offer is
/// swept; an offer removed from the configuration too.
#[tokio::test]
async fn off_sweeps_and_unread_teams_keep_what_is_written() {
    let repos = Repos(Mutex::default());
    let f = world();
    pass(&f, &repos, vec![component()]).run(now(0)).await;
    let blind = Fake {
        teams: None,
        ..world()
    };
    blind
        .written
        .lock()
        .unwrap()
        .extend(f.written.lock().unwrap().clone());
    let r = pass(&blind, &repos, vec![]).run(now(1)).await;
    assert_eq!((r.beat, r.writes, r.deletes), (false, 0, 0));
    assert_eq!(blind.written.lock().unwrap().len(), 1);

    let r = pass(&f, &repos, vec![]).run(now(2)).await;
    assert_eq!(r.deletes, 1, "no longer configured");
    pass(&f, &repos, vec![component()]).run(now(3)).await;
    let off: OffersPass<&Fake, &Repos> = OffersPass::new(&f, vec![component()], false, None);
    let r = off.run(now(4)).await;
    assert_eq!((r.beat, r.deletes), (false, 1));
    assert!(f.written.lock().unwrap().is_empty());
}
