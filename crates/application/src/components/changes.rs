//! RFC 0017 phase 3, « Ce qui a changé »: in the projects pass, the
//! `CHANGELOG.md` at each deployed commit of the kept facets (4 at most),
//! then at the head of its tracked ref; at path 2 without one, the forge's
//! release of the tag. Read through the forge's own state (`blocked_until`,
//! failures), cached per commit and kept only while a pass uses it (T6).
//! `sweep_operations` stays the only writer.

use std::collections::BTreeMap;

use catalog_api::{
    Change, ChangeSection, ChangeSource, Condition, DeployState, DeployVia, Facet, MAX_CHANGES,
    Source, reason,
};
use catalog_domain::changes;
use catalog_domain::interfaces::RepoPath;
use catalog_domain::is_commit;
use catalog_domain::slug::Slug;
use jiff::Timestamp;

use super::{ComponentPass, ComponentReport, FileRead, Forge, ForgeFailure, Poll, failure};

/// Decision 11: the root's only.
const CHANGELOG: &str = "CHANGELOG.md";
/// `ChangelogUnreadable`: one per file read, two per commit at most.
const MAX_CONDITIONS: usize = 8;

/// Where a facet's version was judged this pass (RFC 0017 §4.2): its
/// forge and repository, the head of its tracked ref, whether the forge
/// said the repository public, and the compare link.
#[derive(Clone, Debug)]
pub(super) struct Origin {
    pub i: usize,
    pub slug: Slug,
    pub head: Option<String>,
    pub public: bool,
    pub compare_url: Option<String>,
}

/// A `CHANGELOG.md` at one commit, as this operator keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ChangelogRead {
    Sections(Vec<ChangeSection>),
    Absent,
    /// Too large, binary, not UTF-8 or refused: why, short.
    Unreadable(String),
}

/// What changed in a project, and what of it a public copy may carry.
#[derive(Debug, Default)]
pub(super) struct Changes {
    pub all: Vec<Change>,
    pub public: Vec<Change>,
    pub conditions: Vec<Condition>,
}

/// One deployed commit and the kept Applications that run it.
struct Group<'a> {
    commit: &'a str,
    tag: Option<&'a str>,
    via: DeployVia,
    tracked_ref: Option<&'a str>,
    origin: &'a Origin,
    applications: Vec<String>,
}

fn unreadable(origin: &Origin, commit: &str, why: &str) -> Condition {
    Condition {
        type_: reason::CHANGELOG_UNREADABLE.to_owned(),
        status: "True".to_owned(),
        reason: reason::CHANGELOG_UNREADABLE.to_owned(),
        message: format!(
            "{CHANGELOG} of {} at {}: {why}",
            origin.slug,
            commit.get(..7).unwrap_or(commit)
        ),
        last_transition_time: None,
    }
}

fn count(report: &mut ComponentReport, result: &'static str) {
    let n = report.changelog_reads.entry(result).or_default();
    *n = n.saturating_add(1);
}

impl<S, F: Forge, M, E> ComponentPass<S, F, M, E> {
    /// The changes of the kept `facets`, in their order. `None`: a facet's
    /// forge did not answer, or a read failed; the previous value stays.
    pub(super) async fn changes(
        &mut self,
        facets: &[Facet],
        origins: &BTreeMap<String, Origin>,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Option<Changes> {
        let mut groups: Vec<Group<'_>> = Vec::new();
        let mut unknown = false;
        for f in facets.iter().filter(|f| f.source == Source::Argocd) {
            unknown |= f.state == Some(DeployState::Unknown);
            let (commit, tag) = match f.via {
                Some(DeployVia::Commit) => (f.revision.as_deref(), None),
                Some(DeployVia::Image | DeployVia::Chart) => f
                    .deployed
                    .as_ref()
                    .map_or((None, None), |d| (d.commit.as_deref(), d.tag.as_deref())),
                _ => continue,
            };
            let (Some(commit), Some(via), Some(origin)) = (commit, f.via, origins.get(&f.name))
            else {
                continue;
            };
            let full = groups.len() >= MAX_CHANGES;
            match groups.iter_mut().find(|g| g.commit == commit) {
                Some(g) => g.applications.push(f.name.clone()),
                None if !full && is_commit(commit) => groups.push(Group {
                    commit,
                    tag,
                    via,
                    tracked_ref: f.tracked_ref.as_deref(),
                    origin,
                    applications: vec![f.name.clone()],
                }),
                None => {}
            }
        }
        // Marked before any early exit: what is cached stays for the next pass.
        for g in &groups {
            let o = g.origin;
            let slug = o.slug.to_string();
            if let Some(set) = poll.changelogs_used.get_mut(o.i) {
                set.insert((slug.clone(), g.commit.to_owned()));
                if let Some(h) = &o.head {
                    set.insert((slug.clone(), h.clone()));
                }
            }
            if let (Some(tag), Some(set)) = (g.tag, poll.releases_used.get_mut(o.i)) {
                set.insert((slug, tag.to_owned(), g.commit.to_owned()));
            }
        }
        if unknown {
            return None;
        }
        let mut out = Changes::default();
        for g in groups {
            let o = g.origin;
            let mut change = Change {
                applications: g.applications,
                source: None,
                via: g.via,
                commit: g.commit.to_owned(),
                tracked_ref: g.tracked_ref.map(str::to_owned),
                compare_url: o.compare_url.clone(),
                deployed: None,
                pending: Vec::new(),
                pending_truncated: false,
            };
            match self.changelog(o, g.commit, now, poll, report).await? {
                ChangelogRead::Unreadable(why) => {
                    out.conditions.push(unreadable(o, g.commit, &why));
                    continue;
                }
                // Path 2 only: the release of the tag; path 1 says none.
                ChangelogRead::Absent => {
                    if let Some(tag) = g.tag
                        && let Some(r) = self.release(o, tag, g.commit, now, poll, report).await?
                    {
                        change.source = Some(ChangeSource::Release);
                        change.deployed = Some(r);
                    }
                }
                ChangelogRead::Sections(at) => {
                    change.source = Some(ChangeSource::Changelog);
                    change.deployed = changes::deployed(&at, g.tag).cloned();
                    let head = o.head.as_deref().filter(|h| *h != g.commit && is_commit(h));
                    if let Some(head) = head {
                        match self.changelog(o, head, now, poll, report).await? {
                            ChangelogRead::Sections(now_) => {
                                (change.pending, change.pending_truncated) =
                                    changes::pending(&now_, &at);
                            }
                            ChangelogRead::Unreadable(why) => {
                                out.conditions.push(unreadable(o, head, &why));
                            }
                            ChangelogRead::Absent => {}
                        }
                    }
                }
            }
            if o.public {
                out.public.push(change.clone());
            }
            out.all.push(change);
        }
        out.conditions.truncate(MAX_CONDITIONS);
        Some(out)
    }

    /// `CHANGELOG.md` at `commit`: once, then from the cache while a pass
    /// uses it (a commit never changes). `None`: not read (the forge waits
    /// or failed).
    async fn changelog(
        &mut self,
        o: &Origin,
        commit: &str,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Option<ChangelogRead> {
        let key = (o.slug.to_string(), commit.to_owned());
        if let Some(set) = poll.changelogs_used.get_mut(o.i) {
            set.insert(key.clone());
        }
        let entry = self.forges.get_mut(o.i)?;
        if let Some(c) = entry.changelogs.get(&key).cloned() {
            count(report, "cached");
            return Some(c);
        }
        if entry.blocked_until.is_some_and(|t| t > now) {
            return None;
        }
        let path = RepoPath::parse(CHANGELOG).ok()?;
        report.forge_calls = report.forge_calls.saturating_add(1);
        let read = match entry.client.repo_file(&o.slug, commit, &path).await {
            Ok(FileRead::Found(bytes)) => match changes::sections(&bytes) {
                Some(s) => ChangelogRead::Sections(s),
                None => ChangelogRead::Unreadable("binary or not UTF-8".into()),
            },
            Ok(FileRead::Absent) => ChangelogRead::Absent,
            Ok(FileRead::TooLarge) => ChangelogRead::Unreadable("larger than 1 MiB".into()),
            Err(ForgeFailure::Forbidden) => ChangelogRead::Unreadable("HTTP 403".into()),
            Err(ForgeFailure::Unreachable(m)) if m.starts_with("HTTP 4") => {
                ChangelogRead::Unreadable(m)
            }
            Err(f) => {
                let label = format!("{}:{}", entry.view.id, o.slug);
                if let super::LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report.errors.push(format!("{CHANGELOG} of {label}: {m}"));
                }
                if let Some(x) = poll.failed.get_mut(o.i) {
                    *x = true;
                }
                return None;
            }
        };
        count(
            report,
            match read {
                ChangelogRead::Sections(_) => "read",
                ChangelogRead::Absent => "absent",
                ChangelogRead::Unreadable(_) => "unreadable",
            },
        );
        entry.changelogs.insert(key, read.clone());
        Some(read)
    }

    /// The release of `tag` at `commit`, cleaned: once per `(repository,
    /// tag, commit)`. `Some(None)`: no release (`404`, refused, too large).
    async fn release(
        &mut self,
        o: &Origin,
        tag: &str,
        commit: &str,
        now: Timestamp,
        poll: &mut Poll,
        report: &mut ComponentReport,
    ) -> Option<Option<ChangeSection>> {
        let key = (o.slug.to_string(), tag.to_owned(), commit.to_owned());
        if let Some(set) = poll.releases_used.get_mut(o.i) {
            set.insert(key.clone());
        }
        let entry = self.forges.get_mut(o.i)?;
        if let Some(r) = entry.releases.get(&key) {
            return Some(r.clone());
        }
        if entry.blocked_until.is_some_and(|t| t > now) {
            return None;
        }
        report.forge_calls = report.forge_calls.saturating_add(1);
        let read = match entry.client.release(&o.slug, tag).await {
            Ok(body) => body.map(|b| changes::release(tag, &b)),
            Err(ForgeFailure::Forbidden) => None,
            Err(f) => {
                let label = format!("{}:{}", entry.view.id, o.slug);
                if let super::LocationRead::Unreachable(m) = failure(entry, now, f) {
                    report.errors.push(format!("release {tag} of {label}: {m}"));
                }
                if let Some(x) = poll.failed.get_mut(o.i) {
                    *x = true;
                }
                return None;
            }
        };
        entry.releases.insert(key, read.clone());
        Some(read)
    }
}
