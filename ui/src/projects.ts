import type { Brick, DeployStateView, ProjectDeployment, ProjectLocation, ProjectSummary, ProjectTechnology } from "./client";
import { messages } from "./messages";

/** A ref as shown: a full commit on 7 characters, a name as is. */
function refShown(ref: string): string {
  return /^([0-9a-f]{40}|[0-9a-f]{64})$/.test(ref) ? ref.slice(0, 7) : ref;
}

/** An Application's state on the Déploiements page: a brick no facet judged is `notCompared` (RFC 0017 §4.2). */
export type RowState = DeployStateView | "notCompared";

/** A state in one or two words (`à jour`, `en retard`…). */
export function stateWord(s: RowState): string {
  const t = messages.deploy;
  switch (s) {
    case "notCompared":
      return messages.brick.notCompared;
    case "upToDate":
      return t.upToDate;
    case "behind":
      return t.behindWord;
    case "notComparable":
      return t.notComparableWord;
    case "unknown":
      return t.unknown;
  }
}

/**
 * RFC 0017 §4.5: the state of an Application in words, never by colour
 * alone: `à jour`, `en retard sur develop`, `épinglée sur v2.1.0 · en
 * retard`, `non comparable : …`, `état inconnu`. None for an object.
 */
export function deployState(d: ProjectDeployment): string | undefined {
  const t = messages.deploy;
  if (d.state == null) {
    return undefined;
  }
  const newest = d.newerTags?.[0];
  if (d.state === "behind" && newest) {
    return t.newer(d.newerTags?.length ?? 0, newest);
  }
  const ref = d.trackedRef ? refShown(d.trackedRef) : undefined;
  if ((d.state === "upToDate" || d.state === "behind") && d.pinned && ref) {
    return t.pinned(ref, stateWord(d.state));
  }
  if (d.state === "behind" && ref) {
    return t.behind(ref);
  }
  if (d.state === "notComparable" && d.stateReason) {
    return t.notComparable(t.reasons[d.stateReason]);
  }
  return stateWord(d.state);
}

/** What an Application runs, as shown: its tag (path 2), else its commit on 7 characters. */
export function deployedShown(d: ProjectDeployment): string | undefined {
  return d.deployed?.tag ?? shortCommit(d.revision);
}

/** The project whose repository deploys `brick`, among those the viewer lists (RFC 0017 §4.2): resolved here, never by the API (T7). */
export function deployedBy(brick: Brick, projects: readonly ProjectSummary[]): ProjectSummary | undefined {
  const from = brick.deployedFrom;
  return from ? projects.find((p) => p.repoKeys?.includes(from)) : undefined;
}

/** A brick's state: its facet of the same name on that project; left out of the 32 while all those left out are up to date, `à jour`; otherwise `non comparé`. */
export function brickDeployState(brick: Brick, project: ProjectSummary): string {
  return stateWord(brickState(brick, project));
}

/** The same rule as a state; `d`, the facet of the brick's name, when another listed project has it. */
export function brickState(brick: Brick, project: ProjectSummary | undefined, d = project?.deploy?.find((x) => x.name === brick.name)): RowState {
  if (d?.state) {
    return d.state;
  }
  const o = project?.facetsOmitted;
  return !d && o && o.total > 0 && o.total === o.upToDate ? "upToDate" : "notCompared";
}

/** Ready first? No: refused ones first, they ask for action; then by team and name. */
export function sortProjects(items: readonly ProjectSummary[]): ProjectSummary[] {
  const rank = (p: ProjectSummary): number => (p.ready === true ? 1 : 0);
  return [...items].sort(
    (a, b) =>
      rank(a) - rank(b) ||
      (a.team ?? "").localeCompare(b.team ?? "") ||
      a.name.localeCompare(b.name),
  );
}

/** The first 7 characters of a commit, as forges show it. */
export function shortCommit(head: string | null | undefined): string | undefined {
  return head?.slice(0, 7);
}

/** The forge of a `forge:owner/repo` label. */
function forgeOf(label: string): string {
  return label.split(":")[0] ?? label;
}

/**
 * What the card says of a location against the others (RFC 0007 §4.5):
 * `miroir · en retard sur github`, `miroir · à jour`, or, for a location
 * that is not a mirror, `pas au même commit que github`.
 */
export function mirrorNote(l: ProjectLocation): string | undefined {
  const t = messages.project;
  if (l.mirrorOf) {
    return `${t.mirror} · ${l.behind ? t.behind(forgeOf(l.behind)) : t.inSync}`;
  }
  return l.behind ? t.notSame(forgeOf(l.behind)) : undefined;
}

/** What the card says of a technology's version: `non épinglé` for a `latest` not locked; a `package.json` range is not judged (RFC 0014). */
export function versionNote(t: ProjectTechnology): string | undefined {
  if (t.version.toLowerCase() === "latest" && t.source !== "mise.lock") {
    return messages.tech.unpinned;
  }
  return t.source === "package.json" && t.name === "node" && t.product == null ? messages.tech.range : undefined;
}

/** The end of life of a technology, in words (RFC 0008 §4.5); not judged: `non suivi`. */
export function supportNote(t: ProjectTechnology): { text: string; eol: boolean } {
  const support = t.support ?? "none";
  switch (support) {
    case "maintained":
      return { text: messages.tech.maintained, eol: false };
    case "eol":
      return { text: messages.tech.eol(t.eolFrom), eol: true };
    case "unknown":
      return { text: messages.tech.unknown, eol: false };
    case "none":
      return { text: messages.tech.notJudged, eol: false };
  }
}
