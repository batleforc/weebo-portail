// The Déploiements page (RFC 0017 §4.2, phase 4): one row per Argo CD
// Application, assembled from the projects and the bricks the person
// already lists (threat T8: nothing else, no read of its own). A brick and a
// facet of the same name are one Application: one row, the brick's, with
// the facet's state. Pure, like `queue.ts`.
import type { Brick, DeploySummary, ProjectSummary } from "./client";
import { type RowState, brickState, deployedBy, shortCommit } from "./projects";
import type { TeamFilter } from "./queue";

export type DeployRow = {
  /** The Application's name: unique in Argo CD, so the row's key. */
  name: string;
  kind: "project" | "brick";
  namespace: string;
  /** The project's or the brick's name, for its sheet. */
  owner: string;
  /** Its team; none for a brick (« plateforme »). */
  team: string | undefined;
  version: string | undefined;
  state: RowState;
  deployedAt: string | undefined;
};

export type SortKey = "name" | "component" | "team" | "version" | "state" | "deployedAt";
export type SortDir = "ascending" | "descending";

/** Every row: the bricks first claim their name, then the projects' Applications not already a brick. */
export function deploymentRows(projects: readonly ProjectSummary[], bricks: readonly Brick[]): DeployRow[] {
  const facets = new Map<string, DeploySummary>();
  for (const p of projects) {
    for (const d of p.deploy ?? []) {
      facets.set(d.name, d);
    }
  }
  const rows: DeployRow[] = bricks.map((b) => {
    const by = deployedBy(b, projects);
    const d = by?.deploy?.find((x) => x.name === b.name) ?? facets.get(b.name);
    return {
      name: b.name,
      kind: "brick",
      namespace: b.namespace,
      owner: b.name,
      team: undefined,
      version: d?.version ?? shortCommit(b.revision),
      state: brickState(b, by, d),
      deployedAt: b.deployedAt ?? d?.deployedAt ?? undefined,
    };
  });
  const taken = new Set(bricks.map((b) => b.name));
  for (const p of projects) {
    for (const d of p.deploy ?? []) {
      if (!taken.has(d.name)) {
        taken.add(d.name);
        rows.push({
          name: d.name,
          kind: "project",
          namespace: p.namespace,
          owner: p.name,
          team: p.team ?? undefined,
          version: d.version ?? undefined,
          state: d.state ?? "notCompared",
          deployedAt: d.deployedAt ?? undefined,
        });
      }
    }
  }
  return rows;
}

/** The teams of the rows, for the filter's options. */
export function rowTeams(rows: readonly DeployRow[]): string[] {
  return [...new Set(rows.map((r) => r.team).filter((t) => t !== undefined))].sort((a, b) => a.localeCompare(b));
}

/** RFC 0018's filter: one team, or « plateforme » (the bricks); then, if asked, the late ones only. */
export function filterRows(rows: readonly DeployRow[], filter: TeamFilter, behindOnly: boolean): DeployRow[] {
  return rows.filter(
    (r) =>
      (filter.kind === "all" || (filter.kind === "platform" ? r.kind === "brick" : r.team === filter.team)) &&
      (!behindOnly || r.state === "behind"),
  );
}

export function countRows(rows: readonly DeployRow[]): { behind: number; notComparable: number; total: number } {
  return {
    behind: rows.filter((r) => r.state === "behind").length,
    notComparable: rows.filter((r) => r.state === "notComparable").length,
    total: rows.length,
  };
}

/** En retard, then état inconnu, then non comparable, then the rest (RFC 0017 §4.2). */
const RANK: Record<RowState, number> = { behind: 0, unknown: 1, notComparable: 2, upToDate: 3, notCompared: 3 };

/** The oldest deployment first; never deployed last. */
function byDate(a: DeployRow, b: DeployRow): number {
  const t = (r: DeployRow): number => (r.deployedAt === undefined ? Infinity : Date.parse(r.deployedAt) || Infinity);
  const d = t(a) - t(b);
  return Number.isNaN(d) ? 0 : d;
}

/** Numbers by value: v0.9.0 before v0.10.0. */
const byText = (a: string, b: string): number => a.localeCompare(b, undefined, { numeric: true });

/** The rows by `key`; the default (`state`, ascending) is the page's order. Descending flips the key only: never deployed stays last, names stay A→Z. */
export function sortRows(rows: readonly DeployRow[], key: SortKey, dir: SortDir, platformWord: string): DeployRow[] {
  const text = (r: DeployRow): string => (key === "component" ? r.owner : key === "team" ? (r.team ?? platformWord) : key === "version" ? (r.version ?? "") : r.name);
  const never = (r: DeployRow): number => (key === "deployedAt" && r.deployedAt === undefined ? 1 : 0);
  const sign = dir === "ascending" ? 1 : -1;
  const primary = (a: DeployRow, b: DeployRow): number =>
    key === "state" ? RANK[a.state] - RANK[b.state] || byDate(a, b) : key === "deployedAt" ? byDate(a, b) : byText(text(a), text(b));
  return [...rows].sort((a, b) => never(a) - never(b) || sign * primary(a, b) || byText(a.name, b.name));
}
