// The catalogue (RFC 0013): what a row says of a project without opening
// it, and the filter, sort and grouping of the list. Pure: the table and
// the bay both read these, so a count never contradicts its list.
import type { ProjectCheck, ProjectSummary } from "./client";
import { BUILD_CHECKS, CODE_CHECKS, INTERFACE_CHECKS } from "./health";

/** The worst of a set of checks; `none`: nothing was judged. */
export type Mark = "todo" | "watch" | "ok" | "none";

/** The worst of a set of checks: a dimension's mark in a row or in a card's band. */
export function markOf(checks: readonly Pick<ProjectCheck, "value">[]): Mark {
  if (checks.some((c) => c.value === "todo")) {
    return "todo";
  }
  if (checks.some((c) => c.value === "watch")) {
    return "watch";
  }
  return checks.some((c) => c.value === "ok") ? "ok" : "none";
}

export function codeMark(p: ProjectSummary): Mark {
  return markOf(p.checks.filter((c) => CODE_CHECKS.includes(c.name)));
}

/** Déploiement's checks are the ones no other dimension claims (health.ts). */
export function deployMark(p: ProjectSummary): Mark {
  return markOf(p.checks.filter((c) => !CODE_CHECKS.includes(c.name) && !INTERFACE_CHECKS.includes(c.name) && !BUILD_CHECKS.includes(c.name)));
}

/** From the Build object's counts; `none`: no status, or not readable by the viewer. */
export function buildMark(p: ProjectSummary): Mark {
  const b = p.build;
  if (b == null || b.statuses === 0) {
    return "none";
  }
  if (b.failed > 0) {
    return "todo";
  }
  return b.pending > 0 ? "watch" : "ok";
}

/** A project that is not ready, or with something to do or to watch. */
export function needsAction(p: ProjectSummary): boolean {
  const marks = [codeMark(p), deployMark(p), buildMark(p)];
  return p.ready !== true || marks.includes("todo") || marks.includes("watch");
}

const RANK: Record<Mark, number> = { todo: 0, watch: 1, none: 2, ok: 3 };

function rank(p: ProjectSummary): number {
  if (p.ready !== true) {
    return -1;
  }
  return Math.min(RANK[codeMark(p)], RANK[deployMark(p)], RANK[buildMark(p)]);
}

/** The text of a row, as the filter reads it; compared in memory, never a pattern. */
export function matches(p: ProjectSummary, text: string): boolean {
  const needle = text.trim().toLowerCase();
  if (needle === "") {
    return true;
  }
  return [p.name, p.title, p.description, p.team, p.type, p.lifecycle, ...p.forges].some((v) => v != null && v.toLowerCase().includes(needle));
}

export type StateFilter = "all" | "action" | "ok";
export type SortKey = "state" | "name";

export type Group = { team: string | undefined; items: ProjectSummary[]; action: number };

/**
 * The rows of the catalogue: filtered, sorted (the ones asking for
 * something first, or by name), grouped by team in the order their first
 * row comes.
 */
export function groupsOf(items: readonly ProjectSummary[], opts: { text: string; state: StateFilter; sort: SortKey; team?: string | undefined }): Group[] {
  const kept = items.filter(
    (p) =>
      matches(p, opts.text) &&
      (opts.team === undefined || p.team === opts.team) &&
      (opts.state === "all" || needsAction(p) === (opts.state === "action")),
  );
  const sorted = [...kept].sort((a, b) => (opts.sort === "state" ? rank(a) - rank(b) : 0) || a.name.localeCompare(b.name));
  const groups: Group[] = [];
  for (const p of sorted) {
    const team = p.team ?? undefined;
    let g = groups.find((x) => x.team === team);
    if (g === undefined) {
      g = { team, items: [], action: 0 };
      groups.push(g);
    }
    g.items.push(p);
    g.action += needsAction(p) ? 1 : 0;
  }
  // A project without a team (a public copy not yet read) comes last.
  return groups.sort((a, b) => Number(a.team === undefined) - Number(b.team === undefined) || (a.team ?? "").localeCompare(b.team ?? ""));
}

/** A project of a team the viewer is a member of: a public copy lives in the catalog's namespace, a share is another team's. */
export function isMine(p: ProjectSummary): p is ProjectSummary & { team: string } {
  return p.team != null && !p.shared && p.namespace === `team-${p.team}`;
}

/** The teams whose projects the viewer reads as a member, with their count: the bay's rows. */
export function teamsOf(items: readonly ProjectSummary[]): { team: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const p of items) {
    if (isMine(p)) {
      counts.set(p.team, (counts.get(p.team) ?? 0) + 1);
    }
  }
  return [...counts].map(([team, count]) => ({ team, count })).sort((a, b) => a.team.localeCompare(b.team));
}

/**
 * Any other list of the catalogue (bricks, workspaces): filtered on its
 * words, on whether it asks for something, and sorted those first or by name.
 */
export function listOf<T>(
  items: readonly T[],
  opts: { text: string; state: StateFilter; sort: SortKey },
  read: {
    words: (x: T) => readonly (string | null | undefined)[];
    action: (x: T) => boolean;
    name: (x: T) => string;
    /** Finer than `action` for the sort (à faire before à surveiller); lower first. */
    rank?: (x: T) => number;
  },
): T[] {
  const needle = opts.text.trim().toLowerCase();
  const kept = items.filter(
    (x) =>
      (needle === "" || read.words(x).some((v) => v != null && v.toLowerCase().includes(needle))) &&
      (opts.state === "all" || read.action(x) === (opts.state === "action")),
  );
  const rank = read.rank ?? ((x: T) => (read.action(x) ? 0 : 1));
  return kept.sort((a, b) => (opts.sort === "state" ? rank(a) - rank(b) : 0) || read.name(a).localeCompare(read.name(b)));
}
