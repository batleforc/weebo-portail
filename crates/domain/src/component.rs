//! A declared project (RFC 0007 §4.2, §5.3): is it in a team namespace, are
//! its locations allowed, does each one confirm the team, and which read
//! rights follow from it. Pure functions: the forge answers come in.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{
    Check, CheckValue, ComponentSpec, ComponentStatus, Condition, Descriptor, LABEL_TEAM_NAMESPACE,
    LABEL_WORKSPACE_NAMESPACE, LocationRef, LocationStatus, READY, Visibility, reason, safe_link,
};

use crate::deploy::repo_key;
use crate::descriptor::{self, Hints, names_team};
use crate::slug::Slug;

/// A forge of the configuration, as the core needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeView {
    pub id: String,
    /// The host of its `base_url`, lower case: where a clone URL or a
    /// `github.com/project-slug` annotation points.
    pub host: String,
    /// Owners the operator may read on this forge; nothing else is asked.
    pub allowed_owners: Vec<String>,
}

/// What a forge says of a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoMeta {
    pub private: bool,
    pub default_branch: String,
    pub archived: bool,
    pub url: Option<String>,
}

/// What reading one location gave, for one team.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "a few dozen cached locations (RFC 0007 §10.3): a Box would buy nothing"
)]
pub enum LocationRead {
    /// No useful answer (`404`/`401` on the repository, `5xx`, timeout,
    /// quota): the last state is kept (RFC 0007 §4.3, table of answers).
    Unreachable(String),
    /// Readable, not confirmed for this team: nothing of it is kept.
    NotConfirmed(String),
    /// Unreadable or too large descriptor.
    Invalid(String),
    Confirmed {
        descriptor: Descriptor,
        meta: RepoMeta,
        head: Option<String>,
        /// The forge's `protected` of the default branch (RFC 0010 §4.2).
        protected: Option<bool>,
        /// Other locations its descriptor names (read from the first only).
        hints: Hints,
    },
}

/// What a descriptor (or its absence) means for `team`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "built once per location read and moved into LocationRead: a Box would buy nothing"
)]
pub enum Confirmation {
    Confirmed(Descriptor, Hints),
    NotConfirmed(String),
    Invalid(String),
}

/// `label` is `forge:owner/repo`, for the messages.
pub fn confirm(file: Option<&[u8]>, team: &str, label: &str) -> Confirmation {
    let Some(bytes) = file else {
        return Confirmation::NotConfirmed(format!("no catalog-info.yaml in {label}"));
    };
    match descriptor::parse(bytes) {
        Err(e) => Confirmation::Invalid(format!("catalog-info.yaml of {label}: {e}")),
        Ok(p) => match (p.owner, p.descriptor) {
            (Some(owner), Some(d)) if names_team(&owner, team) => {
                Confirmation::Confirmed(d, p.hints)
            }
            (Some(owner), Some(_)) => Confirmation::NotConfirmed(format!(
                "catalog-info.yaml of {label} names \"{owner}\" as owner, not \"{team}\"."
            )),
            _ => Confirmation::NotConfirmed(format!(
                "catalog-info.yaml of {label} has no Component naming an owner"
            )),
        },
    }
}

/// The team of a namespace: its `platform.weebo.io/team` label, unless it
/// is a workspace namespace (threat T13).
pub fn team_of(labels: &BTreeMap<String, String>) -> Option<&str> {
    if labels.contains_key(LABEL_WORKSPACE_NAMESPACE) {
        return None;
    }
    labels
        .get(LABEL_TEAM_NAMESPACE)
        .map(String::as_str)
        .filter(|t| !t.is_empty())
}

/// The slug of `loc` when its forge is configured and its owner allowed;
/// otherwise the message of `LocationNotAllowed`. Nothing is asked of a
/// forge before this says yes.
pub fn allowed(loc: &LocationRef, forges: &[ForgeView]) -> Result<Slug, String> {
    let label = format!("{}:{}", loc.forge, loc.slug);
    let Some(forge) = forges.iter().find(|f| f.id == loc.forge) else {
        return Err(format!("{label}: forge {:?} is not configured", loc.forge));
    };
    let slug = Slug::parse(&loc.slug).map_err(|e| format!("{label}: {e}"))?;
    // Owners are case-insensitive on every forge, and a location read from
    // a repository URL is lower case (`repo_key`).
    if forge
        .allowed_owners
        .iter()
        .any(|o| o.eq_ignore_ascii_case(slug.owner()))
    {
        Ok(slug)
    } else {
        Err(format!(
            "{label}: owner {:?} is not in allowed_owners",
            slug.owner()
        ))
    }
}

fn condition(type_: &str, ok: bool, reason: &str, message: String) -> Condition {
    Condition {
        type_: type_.to_owned(),
        status: if ok { "True" } else { "False" }.to_owned(),
        reason: reason.to_owned(),
        message,
        last_transition_time: None,
    }
}

/// `Ready=False` with nothing but the team: no field of any repository.
fn refused(team: Option<&str>, reason: &str, message: String) -> ComponentStatus {
    ComponentStatus {
        conditions: vec![condition(READY, false, reason, message)],
        team: team.map(str::to_owned),
        ..ComponentStatus::default()
    }
}

fn located(loc: &LocationRef, meta: &RepoMeta, head: Option<&String>) -> LocationStatus {
    LocationStatus {
        forge: loc.forge.clone(),
        slug: loc.slug.clone(),
        confirmed: true,
        visibility: Some(if meta.private { "private" } else { "public" }.to_owned()),
        default_branch: Some(meta.default_branch.clone()),
        head: head.cloned(),
        archived: Some(meta.archived),
        url: meta.url.as_deref().and_then(safe_link).map(str::to_owned),
        ..LocationStatus::default()
    }
}

fn unconfirmed(loc: &LocationRef) -> LocationStatus {
    LocationStatus {
        forge: loc.forge.clone(),
        slug: loc.slug.clone(),
        confirmed: false,
        ..LocationStatus::default()
    }
}

/// The status of a declaration (RFC 0007 §4.2, §4.3, §5.3), without
/// transition times. `read` gives what the forge said of a location for
/// this team (`None`: not read yet). `previous` is what the object holds:
/// kept when the forge does not answer.
pub fn evaluate(
    spec: &ComponentSpec,
    team: Option<&str>,
    forges: &[ForgeView],
    known_teams: &BTreeSet<String>,
    read: impl Fn(&LocationRef) -> Option<LocationRead>,
    previous: Option<&ComponentStatus>,
) -> ComponentStatus {
    let Some(team) = team else {
        return refused(
            None,
            reason::NOT_A_TEAM_NAMESPACE,
            "the namespace has no platform.weebo.io/team label, or is a workspace namespace".into(),
        );
    };
    for loc in &spec.locations {
        if let Err(message) = allowed(loc, forges) {
            return refused(Some(team), reason::LOCATION_NOT_ALLOWED, message);
        }
    }
    let Some((first, others)) = spec.locations.split_first() else {
        return refused(
            Some(team),
            reason::OWNER_NOT_CONFIRMED,
            "no location".into(),
        );
    };
    let first_label = format!("{}:{}", first.forge, first.slug);
    let (descriptor, first_status, hints) = match read(first) {
        Some(LocationRead::Confirmed {
            descriptor,
            meta,
            head,
            hints,
            ..
        }) => (descriptor, located(first, &meta, head.as_ref()), hints),
        Some(LocationRead::NotConfirmed(m)) => {
            return refused(Some(team), reason::OWNER_NOT_CONFIRMED, m);
        }
        Some(LocationRead::Invalid(m)) => {
            return refused(Some(team), reason::DESCRIPTOR_INVALID, m);
        }
        Some(LocationRead::Unreachable(m)) => {
            // The last state read is kept; only Ready changes.
            return unreachable(previous, team, format!("{first_label}: {m}"));
        }
        None => {
            return unreachable(previous, team, format!("{first_label}: not read yet"));
        }
    };
    let mut conditions = vec![condition(
        READY,
        true,
        reason::READY,
        format!("confirmed by {first_label}"),
    )];
    let mut locations = vec![first_status];
    let mut not_confirmed = Vec::new();
    for loc in others {
        match read(loc) {
            Some(LocationRead::Confirmed { meta, head, .. }) => {
                locations.push(located(loc, &meta, head.as_ref()));
            }
            Some(LocationRead::Unreachable(_)) | None => {
                let kept = previous
                    .and_then(|p| {
                        p.locations
                            .iter()
                            .find(|l| l.forge == loc.forge && l.slug == loc.slug)
                    })
                    .filter(|l| l.confirmed)
                    .cloned();
                if kept.is_none() {
                    not_confirmed.push(format!("{}:{}", loc.forge, loc.slug));
                }
                locations.push(kept.unwrap_or_else(|| unconfirmed(loc)));
            }
            Some(LocationRead::NotConfirmed(_) | LocationRead::Invalid(_)) => {
                not_confirmed.push(format!("{}:{}", loc.forge, loc.slug));
                locations.push(unconfirmed(loc));
            }
        }
    }
    if !not_confirmed.is_empty() {
        conditions.push(condition(
            reason::LOCATION_NOT_CONFIRMED,
            true,
            reason::LOCATION_NOT_CONFIRMED,
            format!("not confirmed, nothing read: {}", not_confirmed.join(", ")),
        ));
    }
    let unknown: Vec<&str> = spec
        .shared_with
        .iter()
        .filter(|t| !known_teams.contains(*t))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        conditions.push(condition(
            reason::UNKNOWN_TEAM,
            true,
            reason::UNKNOWN_TEAM,
            format!("ignored in sharedWith: {}", unknown.join(", ")),
        ));
    }
    // RFC 0014 §4.3: dropped relations are said, never a refusal. An
    // unreachable forge keeps the last status whole, these warnings too.
    if !hints.relation_errors.is_empty() {
        conditions.push(condition(
            reason::RELATION_INVALID,
            true,
            reason::RELATION_INVALID,
            hints
                .relation_errors
                .join("; ")
                .chars()
                .take(1024)
                .collect(),
        ));
    }
    if hints.relations_declared > hints.relations.len() {
        conditions.push(condition(
            reason::RELATIONS_TRUNCATED,
            true,
            reason::RELATIONS_TRUNCATED,
            format!(
                "{} relations declared, {} kept",
                hints.relations_declared,
                hints.relations.len()
            ),
        ));
    }
    ComponentStatus {
        conditions,
        team: Some(team.to_owned()),
        descriptor: Some(descriptor),
        locations,
        relations: hints.relations,
        ..ComponentStatus::default()
    }
}

/// The last state read, Ready false; the relation warnings stay with the
/// relations they speak of (RFC 0014 §4.3), so they do not blink.
fn unreachable(previous: Option<&ComponentStatus>, team: &str, message: String) -> ComponentStatus {
    let mut kept = previous.cloned().unwrap_or_default();
    kept.team = Some(team.to_owned());
    let warnings = kept
        .conditions
        .into_iter()
        .filter(|c| c.type_ == reason::RELATION_INVALID || c.type_ == reason::RELATIONS_TRUNCATED);
    kept.conditions = std::iter::once(condition(READY, false, reason::FORGE_UNREACHABLE, message))
        .chain(warnings)
        .collect();
    kept
}

/// A person, from a `WeeboSiUser` (RFC 0007 §4.2, decision Q36).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserView {
    pub email: Option<String>,
    pub team: Option<String>,
    pub active: bool,
}

/// The apiserver identities of the active members of `team` that have an
/// e-mail (`labsso:<e-mail>`), sorted. A user without e-mail gets nothing.
pub fn members(team: &str, users: &[UserView]) -> Vec<String> {
    let set: BTreeSet<String> = users
        .iter()
        .filter(|u| u.active && u.team.as_deref() == Some(team))
        .filter_map(|u| u.email.as_deref().filter(|e| !e.is_empty()))
        .map(|e| format!("labsso:{e}"))
        .collect();
    set.into_iter().collect()
}

/// A read right by name on one `Component`, for the members of the teams
/// it is shared with (`Role` + `RoleBinding` `catalog-share-<name>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub component: String,
    pub subjects: Vec<String>,
}

/// RFC 0020 §6.4: a read by name on one `CatalogPanel` (`panel`, the
/// `<plugin>.<tab>` tab `key` of `component`), for the members of the teams
/// its `tabs.<key>.sharedWith` lets in (`Role` + `RoleBinding`
/// `catalog-tab-<key>-<component>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelShare {
    pub component: String,
    pub key: String,
    pub panel: String,
    pub subjects: Vec<String>,
}

/// Every read right the operator holds in one team namespace.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NamespaceGrants {
    /// Members of the namespace's team: `RoleBinding catalog-team-readers`
    /// to `catalog-reader`. Empty: no binding.
    pub team_readers: Vec<String>,
    pub shares: Vec<Share>,
    /// RFC 0008 §6.2, with `[features.build]` on: the members of the team
    /// read its `CatalogBuild`s (`RoleBinding catalog-team-build-readers`
    /// to `catalog-build-reader`). Empty: no binding.
    pub build_readers: Vec<String>,
    /// A read by name on `component.<component>`, for the members of the
    /// teams its `tabs.build.sharedWith` lets in (`Role` + `RoleBinding`
    /// `catalog-tab-build-<component>`).
    pub build_shares: Vec<Share>,
    /// RFC 0008 phase 5, with `[features.operations]` on: the same for the
    /// `CatalogOperations` (`catalog-team-operations-readers` to
    /// `catalog-operations-reader`, and `catalog-tab-operations-<component>`).
    pub operations_readers: Vec<String>,
    pub operations_shares: Vec<Share>,
    /// RFC 0020 §6.4, with a plugin tab on: the members of the team read
    /// every `CatalogPanel` of the namespace (`catalog-team-panel-readers`
    /// to `catalog-panel-reader`), and the shares by name.
    pub panel_readers: Vec<String>,
    pub panel_shares: Vec<PanelShare>,
}

impl NamespaceGrants {
    /// The `RoleBinding`s these rights make (RFC 0007 §10.1 `catalog_grants`).
    pub fn bindings(&self) -> usize {
        let readers = [
            &self.team_readers,
            &self.build_readers,
            &self.operations_readers,
            &self.panel_readers,
        ]
        .into_iter()
        .filter(|r| !r.is_empty())
        .count();
        [
            readers,
            self.shares.len(),
            self.build_shares.len(),
            self.operations_shares.len(),
            self.panel_shares.len(),
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }
}

pub const TEAM_READERS: &str = "catalog-team-readers";
pub const SHARE_PREFIX: &str = "catalog-share-";
pub const TEAM_BUILD_READERS: &str = "catalog-team-build-readers";
pub const BUILD_SHARE_PREFIX: &str = "catalog-tab-build-";
pub const TEAM_OPERATIONS_READERS: &str = "catalog-team-operations-readers";
pub const OPERATIONS_SHARE_PREFIX: &str = "catalog-tab-operations-";
/// RFC 0020 §6.4: the plugin tabs, `catalog-tab-<plugin>.<tab>-<component>`.
pub const TEAM_PANEL_READERS: &str = "catalog-team-panel-readers";
pub const PANEL_SHARE_PREFIX: &str = "catalog-tab-";

/// The rights of a sensitive tab in a team namespace (threat T2), Build or
/// Exploitation: its members, and per project the members of the teams
/// [`crate::build::tab_access`] let in.
/// `shared` holds `(component, teams)`; a share with no member is none.
pub fn build_grants(
    team: &str,
    shared: &[(String, Vec<String>)],
    users: &[UserView],
) -> (Vec<String>, Vec<Share>) {
    let shares = shared
        .iter()
        .filter_map(|(component, teams)| {
            let subjects: BTreeSet<String> = teams
                .iter()
                .filter(|t| t.as_str() != team)
                .flat_map(|t| members(t, users))
                .collect();
            (!subjects.is_empty()).then(|| Share {
                component: component.clone(),
                subjects: subjects.into_iter().collect(),
            })
        })
        .collect();
    (members(team, users), shares)
}

/// The rights of a team namespace (threat T6): its members read it; each
/// **ready** component is readable by name by the members of the known
/// teams of its `sharedWith`. Not ready means no share (closed).
pub fn grants(
    team: &str,
    ready: &[(String, Vec<String>)],
    users: &[UserView],
    known_teams: &BTreeSet<String>,
) -> NamespaceGrants {
    let shares = ready
        .iter()
        .filter_map(|(component, shared_with)| {
            let subjects: BTreeSet<String> = shared_with
                .iter()
                .filter(|t| known_teams.contains(*t) && t.as_str() != team)
                .flat_map(|t| members(t, users))
                .collect();
            (!subjects.is_empty()).then(|| Share {
                component: component.clone(),
                subjects: subjects.into_iter().collect(),
            })
        })
        .collect();
    NamespaceGrants {
        team_readers: members(team, users),
        shares,
        ..NamespaceGrants::default()
    }
}

/// A repository of the mirrors source (`ForgejoRepository`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorView {
    pub owner: String,
    pub name: String,
    /// `spec.migrate.cloneAddr`: the repository it mirrors.
    pub clone_addr: Option<String>,
}

/// The `Component` names and specs to keep in `catalog-unclaimed`: the
/// mirrors no team declared (RFC 0007 §4.2). `declared` holds
/// `(forge, slug)` in lower case.
pub fn discovered(
    forge: &str,
    mirrors: &[MirrorView],
    declared: &BTreeSet<(String, String)>,
) -> Vec<(String, ComponentSpec)> {
    let mut out: BTreeMap<String, ComponentSpec> = BTreeMap::new();
    for m in mirrors {
        let slug = format!("{}/{}", m.owner, m.name);
        if Slug::parse(&slug).is_err()
            || declared.contains(&(forge.to_owned(), slug.to_lowercase()))
        {
            continue;
        }
        let name: String = format!("{forge}.{}.{}", m.owner, m.name)
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        if name.len() > 253 || name.ends_with(['-', '.']) {
            continue;
        }
        out.insert(
            name,
            ComponentSpec {
                locations: vec![LocationRef {
                    forge: forge.to_owned(),
                    slug,
                }],
                visibility: catalog_api::Visibility::Team,
                shared_with: Vec::new(),
                tabs: Default::default(),
            },
        );
    }
    out.into_iter().collect()
}

/// `forge:owner/repo`, the label of a location in messages and status.
pub fn label(loc: &LocationRef) -> String {
    format!("{}:{}", loc.forge, loc.slug)
}

fn same(a: &LocationRef, b: &LocationRef) -> bool {
    a.forge == b.forge && a.slug.eq_ignore_ascii_case(&b.slug)
}

/// A mirror (a `ForgejoRepository` on forge `mirror.forge`) and the
/// repository it clones, when that one is on a configured forge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorLink {
    pub mirror: LocationRef,
    pub source: LocationRef,
}

/// The location a clone URL points to: its host must be a configured
/// forge's, its path a [`Slug`]. Anything else is no location (T8).
pub fn location_of_url(url: &str, forges: &[ForgeView]) -> Option<LocationRef> {
    let key = repo_key(url)?;
    let (host, path) = key.split_once('/')?;
    let forge = forges.iter().find(|f| f.host == host)?;
    let slug = Slug::parse(path).ok()?;
    Some(LocationRef {
        forge: forge.id.clone(),
        slug: slug.to_string(),
    })
}

/// The mirror relations of the `forgejo-cr` source on forge `forge`.
pub fn mirror_links(forge: &str, mirrors: &[MirrorView], forges: &[ForgeView]) -> Vec<MirrorLink> {
    mirrors
        .iter()
        .filter_map(|m| {
            let mirror = Slug::parse(&format!("{}/{}", m.owner, m.name)).ok()?;
            let source = location_of_url(m.clone_addr.as_deref()?, forges)?;
            Some(MirrorLink {
                mirror: LocationRef {
                    forge: forge.to_owned(),
                    slug: mirror.to_string(),
                },
                source,
            })
        })
        .collect()
}

/// Most locations a project gains beyond its declaration.
pub const MAX_ATTACHED: usize = 8;

/// The locations a project may gain beyond what the team declared (RFC
/// 0007 §4.2, « Un dépôt sur plusieurs forges »): the other side of a
/// mirror relation of a declared location, and what the first location's
/// descriptor names (`hints`). Only allowed ones (an undeclared location
/// outside `allowed_owners` is dropped, never asked), none declared, 8 at
/// most. Each is attached only once its own descriptor confirms the team.
pub fn candidates(
    declared: &[LocationRef],
    hints: &Hints,
    links: &[MirrorLink],
    forges: &[ForgeView],
) -> Vec<LocationRef> {
    let github = hints.github.as_ref().and_then(|slug| {
        forges
            .iter()
            .find(|f| f.host == "github.com")
            .map(|f| LocationRef {
                forge: f.id.clone(),
                slug: slug.to_string(),
            })
    });
    let mirrored = links.iter().filter_map(|l| {
        if declared.iter().any(|d| same(d, &l.mirror)) {
            Some(l.source.clone())
        } else if declared.iter().any(|d| same(d, &l.source)) {
            Some(l.mirror.clone())
        } else {
            None
        }
    });
    let mut out: Vec<LocationRef> = Vec::new();
    for loc in mirrored
        .chain(github)
        .chain(hints.locations.iter().cloned())
    {
        if out.len() >= MAX_ATTACHED {
            break;
        }
        if allowed(&loc, forges).is_ok()
            && !declared.iter().chain(out.iter()).any(|d| same(d, &loc))
        {
            out.push(loc);
        }
    }
    out
}

/// Appends the attached locations that are confirmed to a confirmed
/// project's status. One that is not confirmed is not listed at all: the
/// team did not declare it (threat T5). One whose forge does not answer
/// keeps what `previous` held of it.
pub fn attach(
    status: &mut ComponentStatus,
    attached: &[LocationRef],
    read: impl Fn(&LocationRef) -> Option<LocationRead>,
    previous: Option<&ComponentStatus>,
) {
    if status.descriptor.is_none() {
        return;
    }
    for loc in attached {
        // A kept status (first location unreachable) already holds them.
        if status
            .locations
            .iter()
            .any(|l| l.forge == loc.forge && l.slug == loc.slug)
        {
            continue;
        }
        let entry = match read(loc) {
            Some(LocationRead::Confirmed { meta, head, .. }) => {
                Some(located(loc, &meta, head.as_ref()))
            }
            Some(LocationRead::Unreachable(_)) | None => previous
                .and_then(|p| {
                    p.locations
                        .iter()
                        .find(|l| l.forge == loc.forge && l.slug == loc.slug)
                })
                .filter(|l| l.confirmed)
                .cloned(),
            Some(LocationRead::NotConfirmed(_) | LocationRead::Invalid(_)) => None,
        };
        status.locations.extend(entry);
    }
}

/// The `mirror` check (RFC 0008 §4.2, onglet Code): « à surveiller » when
/// two confirmed locations are not at the same commit. Each location is
/// compared with its mirror source when that one is confirmed, else with
/// the first location; `behind` names the one it differs from. No check
/// below two locations with a head.
pub fn mirror_check(status: &mut ComponentStatus, links: &[MirrorLink]) -> Option<Check> {
    let heads: Vec<(LocationRef, String)> = status
        .locations
        .iter()
        .filter(|l| l.confirmed)
        .filter_map(|l| {
            l.head.clone().map(|h| {
                (
                    LocationRef {
                        forge: l.forge.clone(),
                        slug: l.slug.clone(),
                    },
                    h,
                )
            })
        })
        .collect();
    let first = heads.first().cloned();
    let mut behind = Vec::new();
    for l in status.locations.iter_mut() {
        let me = LocationRef {
            forge: l.forge.clone(),
            slug: l.slug.clone(),
        };
        // As the status spells it, when the source is one of its locations.
        let source = links.iter().find(|k| same(&k.mirror, &me)).map(|k| {
            heads
                .iter()
                .find(|(r, _)| same(r, &k.source))
                .map_or_else(|| k.source.clone(), |(r, _)| r.clone())
        });
        l.mirror_of = source.as_ref().map(label);
        l.behind = None;
        let Some(head) = l.head.as_ref().filter(|_| l.confirmed) else {
            continue;
        };
        let reference = source
            .and_then(|s| heads.iter().find(|(r, _)| same(r, &s)).cloned())
            .or_else(|| first.clone())
            .filter(|(r, _)| !same(r, &me));
        if let Some((r, h)) = reference
            && h != *head
        {
            let verb = if l.mirror_of.is_some() {
                "is behind"
            } else {
                "is not at the commit of"
            };
            behind.push(format!("{} {verb} {}", label(&me), label(&r)));
            l.behind = Some(label(&r));
        }
    }
    if heads.len() < 2 {
        return None;
    }
    let message = if behind.is_empty() {
        "every location is at the same commit".to_owned()
    } else {
        behind.join("; ").chars().take(1024).collect()
    };
    Some(Check {
        name: "mirror".into(),
        value: if behind.is_empty() {
            CheckValue::Ok
        } else {
            CheckValue::Watch
        },
        reason: if behind.is_empty() {
            "SameCommit"
        } else {
            "NotSameCommit"
        }
        .into(),
        message,
    })
}

/// The name of the public copy of `namespace/name` in `catalog-public`:
/// `<namespace>.<name>`, so two teams never share one (correction V11).
/// `None` past 253 characters: such a project is not published.
pub fn copy_name(namespace: &str, name: &str) -> Option<String> {
    let n = format!("{namespace}.{name}");
    (n.len() <= 253).then_some(n)
}

/// Published while `Public`, in a team namespace, with a confirmed
/// descriptor (kept while its forge does not answer, like every right);
/// refused or emptied: no copy (RFC 0007 §10.2, closed).
pub fn published(spec: &ComponentSpec, status: &ComponentStatus) -> bool {
    spec.visibility == Visibility::Public && status.team.is_some() && status.descriptor.is_some()
}

#[cfg(test)]
mod tests;
