//! A declared project (RFC 0007 §4.2, §5.3): is it in a team namespace, are
//! its locations allowed, does each one confirm the team, and which read
//! rights follow from it. Pure functions: the forge answers come in.

use std::collections::{BTreeMap, BTreeSet};

use catalog_api::{
    ComponentSpec, ComponentStatus, Condition, Descriptor, LABEL_TEAM_NAMESPACE,
    LABEL_WORKSPACE_NAMESPACE, LocationRef, LocationStatus, READY, reason, safe_link,
};

use crate::descriptor::{self, names_team};
use crate::slug::Slug;

/// A forge of the configuration, as the core needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeView {
    pub id: String,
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
    },
}

/// What a descriptor (or its absence) means for `team`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmation {
    Confirmed(Descriptor),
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
            (Some(owner), Some(d)) if names_team(&owner, team) => Confirmation::Confirmed(d),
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
    if forge.allowed_owners.iter().any(|o| o == slug.owner()) {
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
    let (descriptor, first_status) = match read(first) {
        Some(LocationRead::Confirmed {
            descriptor,
            meta,
            head,
        }) => (descriptor, located(first, &meta, head.as_ref())),
        Some(LocationRead::NotConfirmed(m)) => {
            return refused(Some(team), reason::OWNER_NOT_CONFIRMED, m);
        }
        Some(LocationRead::Invalid(m)) => {
            return refused(Some(team), reason::DESCRIPTOR_INVALID, m);
        }
        Some(LocationRead::Unreachable(m)) => {
            // The last state read is kept; only Ready changes.
            let mut kept = previous.cloned().unwrap_or_default();
            kept.team = Some(team.to_owned());
            kept.conditions = vec![condition(
                READY,
                false,
                reason::FORGE_UNREACHABLE,
                format!("{first_label}: {m}"),
            )];
            return kept;
        }
        None => {
            let mut kept = previous.cloned().unwrap_or_default();
            kept.team = Some(team.to_owned());
            kept.conditions = vec![condition(
                READY,
                false,
                reason::FORGE_UNREACHABLE,
                format!("{first_label}: not read yet"),
            )];
            return kept;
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
    ComponentStatus {
        conditions,
        team: Some(team.to_owned()),
        descriptor: Some(descriptor),
        locations,
        ..ComponentStatus::default()
    }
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

/// Every read right the operator holds in one team namespace.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NamespaceGrants {
    /// Members of the namespace's team: `RoleBinding catalog-team-readers`
    /// to `catalog-reader`. Empty: no binding.
    pub team_readers: Vec<String>,
    pub shares: Vec<Share>,
}

pub const TEAM_READERS: &str = "catalog-team-readers";
pub const SHARE_PREFIX: &str = "catalog-share-";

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
    }
}

/// A repository of the mirrors source (`ForgejoRepository`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorView {
    pub owner: String,
    pub name: String,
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
            },
        );
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests;
