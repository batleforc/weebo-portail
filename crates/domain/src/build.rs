//! The Build tab (RFC 0008 phase 3): the statuses of a head commit as each
//! forge answers them, read strictly (threat T7), the `ci` and `lint`
//! checks drawn from them, the tabs and the object each one is written in
//! (`StatusWriter::for_tab`, threat T1), who reads a sensitive tab (§5.2,
//! threat T2), and which brick has a Build (decision V1, threat T14).
//! Pure functions: the forge answers come in.

use std::collections::BTreeSet;

use catalog_api::{
    BuildHead, CatalogBuildStatus, Check, CheckValue, CommitStatus, ComponentSpec, Condition,
    LABEL_OWNER, LocationRef, MAX_CHECKS, MAX_STATUSES, StatusState, Visibility, reason,
};
use serde::Deserialize;

use crate::ApplicationView;
use crate::component::{ForgeView, allowed, location_of_url};

pub const CI: &str = "ci";
pub const LINT: &str = "lint";
/// Largest statuses answer read: 64 statuses are a few dozen KiB.
pub const MAX_BYTES: usize = 1024 * 1024;
const MAX_NAME: usize = 128;
const MAX_DATE: usize = 64;

/// The five tabs of a card, always in this order (RFC 0008 §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tab {
    Code,
    Interfaces,
    Deployment,
    Build,
    Operations,
}

/// The object a tab is written in: the RBAC separates objects, not parts
/// of one (decision R2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabObject {
    Component,
    CatalogBuild,
    CatalogOperations,
}

impl Tab {
    pub const fn object(self) -> TabObject {
        match self {
            Self::Code | Self::Interfaces | Self::Deployment => TabObject::Component,
            Self::Build => TabObject::CatalogBuild,
            Self::Operations => TabObject::CatalogOperations,
        }
    }
}

/// A feature's judgements (RFC 0008 §5.1): its tab says where they are
/// written. No I/O.
pub trait CheckProvider {
    type Facts: ?Sized;
    fn tab(&self) -> Tab;
    fn checks(&self, facts: &Self::Facts) -> Vec<Check>;
}

/// The only way checks reach a status (RFC 0008 §5.1, invariant): each lands
/// in the object of its tab, so a Build check never reaches the
/// `Component`, which more people read (threat T1).
#[derive(Debug, Default)]
pub struct StatusWriter {
    component: Vec<Check>,
    build: Vec<Check>,
    operations: Vec<Check>,
}

impl StatusWriter {
    /// The checks of the object of `tab`.
    pub fn for_tab(&mut self, tab: Tab) -> &mut Vec<Check> {
        match tab.object() {
            TabObject::Component => &mut self.component,
            TabObject::CatalogBuild => &mut self.build,
            TabObject::CatalogOperations => &mut self.operations,
        }
    }

    pub fn write<P: CheckProvider>(&mut self, provider: &P, facts: &P::Facts) {
        let checks = provider.checks(facts);
        self.for_tab(provider.tab()).extend(checks);
    }

    /// The checks of the `Component` and of the `CatalogBuild`, bounded.
    pub fn into_parts(self) -> (Vec<Check>, Vec<Check>) {
        let bound = |mut v: Vec<Check>| {
            v.truncate(MAX_CHECKS);
            v
        };
        (bound(self.component), bound(self.build))
    }
}

/// Why an answer of statuses is refused: nothing is read from it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StatusError {
    #[error("statuses answer larger than {MAX_BYTES} bytes")]
    TooLarge,
    #[error("unexpected statuses answer")]
    Shape,
}

/// A link kept only when it is `https://` on the forge's own host (threat
/// T7): no user part, no other host, nothing else.
pub fn forge_link(link: Option<&str>, host: &str) -> Option<String> {
    let link = link?.trim();
    let rest = link.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let ok = !authority.is_empty()
        && !authority.contains('@')
        && authority.eq_ignore_ascii_case(host)
        && link.len() <= 2048
        && !link.chars().any(char::is_control);
    ok.then(|| link.to_owned())
}

/// A name or a date as text: control characters dropped, bounded. Never
/// interpreted (RFC 0008 §7.3); the portal escapes it.
fn text(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn status(
    name: &str,
    state: StatusState,
    date: Option<&str>,
    link: Option<&str>,
    host: &str,
) -> Option<CommitStatus> {
    let name = text(name, MAX_NAME);
    (!name.is_empty()).then(|| CommitStatus {
        name,
        state,
        lint: false,
        date: date.map(|d| text(d, MAX_DATE)).filter(|d| !d.is_empty()),
        link: forge_link(link, host),
    })
}

/// 64 at most, one per name (the first one the forge lists).
fn bounded(all: impl Iterator<Item = CommitStatus>) -> Vec<CommitStatus> {
    let mut seen = BTreeSet::new();
    all.filter(|s| seen.insert(s.name.clone()))
        .take(MAX_STATUSES)
        .collect()
}

fn read<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, StatusError> {
    if bytes.len() > MAX_BYTES {
        return Err(StatusError::TooLarge);
    }
    serde_json::from_slice(bytes).map_err(|_| StatusError::Shape)
}

#[derive(Deserialize)]
struct Combined<'a> {
    /// Absent or `null`: a commit without a status.
    #[serde(borrow, default)]
    statuses: Option<Vec<CombinedStatus<'a>>>,
}

#[derive(Deserialize)]
struct CombinedStatus<'a> {
    #[serde(borrow)]
    context: std::borrow::Cow<'a, str>,
    #[serde(borrow)]
    state: std::borrow::Cow<'a, str>,
    #[serde(borrow, default)]
    target_url: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, default)]
    updated_at: Option<std::borrow::Cow<'a, str>>,
}

/// `GET …/commits/{ref}/status` of Forgejo [R10] and GitHub [R6]: the
/// combined status, one entry per context. States: `success`; `failure`,
/// `error`; `pending`; anything else (Forgejo's `warning`) is `other`.
pub fn parse_combined(bytes: &[u8], host: &str) -> Result<Vec<CommitStatus>, StatusError> {
    let c: Combined = read(bytes)?;
    Ok(bounded(c.statuses.iter().flatten().filter_map(|s| {
        let state = match s.state.as_ref() {
            "success" => StatusState::Success,
            "failure" | "error" => StatusState::Failure,
            "pending" => StatusState::Pending,
            _ => StatusState::Other,
        };
        status(
            &s.context,
            state,
            s.updated_at.as_deref(),
            s.target_url.as_deref(),
            host,
        )
    })))
}

#[derive(Deserialize)]
struct CheckRuns<'a> {
    #[serde(borrow, default)]
    check_runs: Option<Vec<CheckRun<'a>>>,
}

#[derive(Deserialize)]
struct CheckRun<'a> {
    #[serde(borrow)]
    name: std::borrow::Cow<'a, str>,
    #[serde(borrow, default)]
    status: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, default)]
    conclusion: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, default)]
    html_url: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, default)]
    completed_at: Option<std::borrow::Cow<'a, str>>,
}

/// `GET …/commits/{ref}/check-runs` of GitHub [R6], where Actions writes.
/// Not `completed`: pending. Conclusions `success`; `failure`,
/// `timed_out`; the rest (`neutral`, `cancelled`, `skipped`,
/// `action_required`) is `other`.
pub fn parse_check_runs(bytes: &[u8], host: &str) -> Result<Vec<CommitStatus>, StatusError> {
    let c: CheckRuns = read(bytes)?;
    Ok(bounded(c.check_runs.iter().flatten().filter_map(|r| {
        let state = match (r.status.as_deref(), r.conclusion.as_deref()) {
            (Some("completed"), Some("success")) => StatusState::Success,
            (Some("completed"), Some("failure" | "timed_out")) => StatusState::Failure,
            (Some("completed"), _) => StatusState::Other,
            _ => StatusState::Pending,
        };
        status(
            &r.name,
            state,
            r.completed_at.as_deref(),
            r.html_url.as_deref(),
            host,
        )
    })))
}

#[derive(Deserialize)]
struct GitlabStatus<'a> {
    #[serde(borrow)]
    name: std::borrow::Cow<'a, str>,
    #[serde(borrow)]
    status: std::borrow::Cow<'a, str>,
    #[serde(borrow, default)]
    target_url: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, default)]
    finished_at: Option<std::borrow::Cow<'a, str>>,
}

/// `GET /projects/:id/repository/commits/:sha/statuses` of GitLab [R7]. Its
/// values are not listed by the RFC's source (§15, « À confirmer » 3):
/// `success`; `failed`; the states of a job still to run (`pending`,
/// `running`, `created`, `waiting_for_resource`, `preparing`, `scheduled`,
/// `manual`) are pending; anything else is `other`, never `success`.
pub fn parse_gitlab(bytes: &[u8], host: &str) -> Result<Vec<CommitStatus>, StatusError> {
    let all: Vec<GitlabStatus> = read(bytes)?;
    Ok(bounded(all.iter().filter_map(|s| {
        let state = match s.status.as_ref() {
            "success" => StatusState::Success,
            "failed" => StatusState::Failure,
            "pending"
            | "running"
            | "created"
            | "waiting_for_resource"
            | "preparing"
            | "scheduled"
            | "manual" => StatusState::Pending,
            _ => StatusState::Other,
        };
        status(
            &s.name,
            state,
            s.finished_at.as_deref(),
            s.target_url.as_deref(),
            host,
        )
    })))
}

/// One answer of a forge about a commit's statuses, as read: the parser
/// runs on it in the pass, with the forge's host for the links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusBody {
    /// Forgejo's and GitHub's combined status.
    Combined(Vec<u8>),
    /// GitHub's check runs.
    CheckRuns(Vec<u8>),
    /// GitLab's statuses.
    Gitlab(Vec<u8>),
}

/// Every answer parsed, then one entry per name and 64 at most.
pub fn parse_answers(bodies: &[StatusBody], host: &str) -> Result<Vec<CommitStatus>, StatusError> {
    let mut all = Vec::new();
    for b in bodies {
        all.extend(match b {
            StatusBody::Combined(x) => parse_combined(x, host)?,
            StatusBody::CheckRuns(x) => parse_check_runs(x, host)?,
            StatusBody::Gitlab(x) => parse_gitlab(x, host)?,
        });
    }
    Ok(bounded(all.into_iter()))
}

/// A status whose name holds a word of `lint_contexts` is a lint (RFC 0008
/// §4.2), case aside.
pub fn classify(statuses: &mut [CommitStatus], lint_contexts: &[String]) {
    for s in statuses {
        let name = s.name.to_lowercase();
        s.lint = lint_contexts
            .iter()
            .any(|w| !w.is_empty() && name.contains(&w.to_lowercase()));
    }
}

/// What the Build feature judges: the head and its statuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildFacts {
    pub head: BuildHead,
    pub statuses: Vec<CommitStatus>,
}

/// `ci` and `lint` (RFC 0008 §4.2): written in the `CatalogBuild` only.
pub struct BuildChecks;

fn short(commit: &str) -> String {
    commit.chars().take(7).collect()
}

fn judged(
    name: &str,
    statuses: &[&CommitStatus],
    facts: &BuildFacts,
    pending_watch: bool,
) -> Option<Check> {
    if statuses.is_empty() {
        return None;
    }
    let failing: Vec<&str> = statuses
        .iter()
        .filter(|s| s.state == StatusState::Failure)
        .map(|s| s.name.as_str())
        .collect();
    let pending: Vec<&str> = statuses
        .iter()
        .filter(|s| s.state == StatusState::Pending)
        .map(|s| s.name.as_str())
        .collect();
    let at = format!("on {} ({})", facts.head.branch, short(&facts.head.commit));
    let (value, reason, message) = if !failing.is_empty() {
        (
            CheckValue::Todo,
            "Failing",
            format!("failing {at}: {}", failing.join(", ")),
        )
    } else if pending_watch && !pending.is_empty() {
        (
            CheckValue::Watch,
            "Pending",
            format!("pending {at}: {}", pending.join(", ")),
        )
    } else {
        (CheckValue::Ok, "Passing", format!("no failure {at}"))
    };
    Some(Check {
        name: name.into(),
        value,
        reason: reason.into(),
        message: message.chars().take(1024).collect(),
    })
}

impl CheckProvider for BuildChecks {
    type Facts = BuildFacts;

    fn tab(&self) -> Tab {
        Tab::Build
    }

    /// `ci`: « à faire » when a status fails, « à surveiller » when one is
    /// pending; `lint`: « à faire » when a lint status fails. No status of
    /// a kind: no check of it (a project without CI has no `ci` line).
    fn checks(&self, facts: &BuildFacts) -> Vec<Check> {
        let (lint, ci): (Vec<&CommitStatus>, Vec<&CommitStatus>) =
            facts.statuses.iter().partition(|s| s.lint);
        judged(CI, &ci, facts, true)
            .into_iter()
            .chain(judged(LINT, &lint, facts, false))
            .collect()
    }
}

/// The `status` of a `CatalogBuild`. `permission_missing`: the forge
/// refused the statuses, which is not a project without CI (§4.5).
pub fn build_status(
    facts: Option<&BuildFacts>,
    checks: Vec<Check>,
    permission_missing: bool,
) -> CatalogBuildStatus {
    let count = |state| {
        facts.map(|f| {
            u32::try_from(f.statuses.iter().filter(|s| s.state == state).count())
                .unwrap_or(u32::MAX)
        })
    };
    CatalogBuildStatus {
        conditions: if permission_missing {
            vec![Condition {
                type_: reason::FORGE_PERMISSION_MISSING.into(),
                status: "True".into(),
                reason: reason::FORGE_PERMISSION_MISSING.into(),
                message: "the forge refused the commit statuses (403): grant the read permission"
                    .into(),
                last_transition_time: None,
            }]
        } else {
            Vec::new()
        },
        head: facts.map(|f| f.head.clone()),
        statuses: facts.map(|f| f.statuses.clone()).unwrap_or_default(),
        checks,
        failed: count(StatusState::Failure),
        pending: count(StatusState::Pending),
    }
}

/// Who reads a sensitive tab of a project (RFC 0008 §5.2), besides the
/// owning team, whose members always do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabAccess {
    /// Teams granted a read by name on this tab object.
    pub teams: Vec<String>,
    /// Teams of `sharedWith` that cannot read the project: nothing for them,
    /// and the warning `TabWiderThanProject`.
    pub wider: Vec<String>,
    /// A copy in `catalog-public` (the tab and its project are `Public`).
    pub public: bool,
}

/// The tab `tab` (`build`, `operations`) of a project of `team`. Absent or
/// not set: the owning team alone (closed). Never wider than the project:
/// a team that cannot read the project gets nothing (threat T2).
pub fn tab_access(
    spec: &ComponentSpec,
    team: &str,
    known: &BTreeSet<String>,
    tab: &str,
) -> TabAccess {
    let Some(t) = spec.tabs.get(tab) else {
        return TabAccess::default();
    };
    let project_public = spec.visibility == Visibility::Public;
    let reads_project = |name: &str| {
        known.contains(name) && (project_public || spec.shared_with.iter().any(|s| s == name))
    };
    let mut access = TabAccess {
        public: project_public && t.visibility == Some(Visibility::Public),
        ..TabAccess::default()
    };
    let wanted: BTreeSet<&str> = t.shared_with.iter().map(String::as_str).collect();
    for name in wanted {
        if name == team {
            continue;
        }
        if reads_project(name) {
            access.teams.push(name.to_owned());
        } else {
            access.wider.push(name.to_owned());
        }
    }
    access
}

/// The warning of a `Component` whose tab names teams that cannot read it.
pub fn wider_warning(tab: &str, wider: &[String]) -> Option<Condition> {
    (!wider.is_empty()).then(|| Condition {
        type_: reason::TAB_WIDER_THAN_PROJECT.into(),
        status: "True".into(),
        reason: reason::TAB_WIDER_THAN_PROJECT.into(),
        message: format!(
            "tabs.{tab}.sharedWith names {}, which cannot read this project. No access granted to it.",
            wider
                .iter()
                .map(|w| format!("{w:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
        .chars()
        .take(1024)
        .collect(),
        last_transition_time: None,
    })
}

/// The Build of a brick (RFC 0008 §4.2, decision V1): the repository of its
/// `Application`, when it is on a configured forge and its owner allowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrickBuild {
    /// Labelled for `team`: read only once the repository's descriptor
    /// names the same team.
    Team { team: String, location: LocationRef },
    /// Global (no owner label): read only when its `Application` belongs to
    /// a platform `AppProject`, which only admins write.
    Global { location: LocationRef },
}

pub fn brick_build(
    app: &ApplicationView,
    forges: &[ForgeView],
    platform_projects: &[String],
) -> Option<BrickBuild> {
    let location = app
        .repo_urls
        .first()
        .and_then(|u| location_of_url(u, forges))
        .filter(|l| allowed(l, forges).is_ok())?;
    match app.labels.get(LABEL_OWNER).filter(|o| !o.is_empty()) {
        Some(team) => Some(BrickBuild::Team {
            team: team.clone(),
            location,
        }),
        None => app
            .project
            .as_ref()
            .filter(|p| platform_projects.iter().any(|x| x == *p))
            .map(|_| BrickBuild::Global { location }),
    }
}

#[cfg(test)]
mod tests;
