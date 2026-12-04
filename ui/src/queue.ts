// « Ce qui bloque » (RFC 0013 phase 2): one list of what asks for a gesture,
// my workspaces, the failing CI and the checks on my projects, à faire
// before à surveiller. Pure: the table, the home page's verdict and the
// bay's count read the same rows, so they never disagree. RFC 0018 phase 4:
// a team filter, and the bricks under « plateforme » only (decision 7):
// the home page's verdict and « le plus urgent » read the default rows.
import { needsAttention } from "./bricks";
import type { Brick, FailingCi, HomeAlert, HomeBlocks, ProjectCheck, Workspace } from "./client";
import { BUILD_CHECKS, OPERATIONS_CHECKS, diagnosticOf, phraseOf, sortChecks } from "./health";
import type { CoreTab as Tab } from "./route";

export type Level = "todo" | "watch";

export type QueueRow =
  | { kind: "workspace"; key: string; level: Level; w: Workspace; headline: string; rest: string[] }
  | { kind: "ci"; key: string; level: "todo"; f: FailingCi }
  | { kind: "check"; key: string; level: Level; namespace: string; name: string; title: string; c: ProjectCheck; tab: Tab }
  | { kind: "brick"; key: string; level: Level; b: Brick }
  | { kind: "alert"; key: string; level: Level; a: HomeAlert }
  | { kind: "source"; key: string; level: "watch"; id: string };

/** « toutes » (the default), one team, or « plateforme » (the bricks). */
export type TeamFilter = { kind: "all" } | { kind: "platform" } | { kind: "team"; team: string };

/** A workspace that asks for something: failed, a diagnostic, a check to do or to watch. */
export function workspaceLevel(w: Workspace): Level | undefined {
  const flagged = w.checks.filter((c) => c.value === "todo" || c.value === "watch");
  if (w.state === "failed" || flagged.some((c) => c.value === "todo")) {
    return "todo";
  }
  return flagged.length > 0 || w.diagnostics.length > 0 ? "watch" : undefined;
}

/** The tab of a project's card where a check is read. */
export function tabOf(c: ProjectCheck): Tab {
  if (BUILD_CHECKS.includes(c.name)) {
    return "build";
  }
  if (OPERATIONS_CHECKS.includes(c.name)) {
    return "exploitation";
  }
  return c.name === "argocd" || c.name === "objects" ? "deploiement" : "code";
}

export function queueOf(workspaces: readonly Workspace[], blocks: HomeBlocks | undefined, failedWord: string): QueueRow[] {
  const rows: QueueRow[] = [];
  for (const w of workspaces) {
    const level = workspaceLevel(w);
    if (level !== undefined) {
      const flagged = sortChecks(w.checks).filter((c) => c.value === "todo" || c.value === "watch");
      const lines = [...w.diagnostics.map((g) => diagnosticOf(g.name).text), ...flagged.map((c) => phraseOf(c).text)];
      rows.push({ kind: "workspace", key: `w/${w.name}`, level, w, headline: lines[0] ?? failedWord, rest: lines.slice(1) });
    }
  }
  for (const f of blocks?.failing ?? []) {
    rows.push({ kind: "ci", key: `ci/${f.namespace}/${f.name}/${f.status}`, level: "todo", f });
  }
  // The failing list says the CI better than its check: not twice.
  const skipBuild = blocks?.failing != null;
  for (const p of blocks?.todo ?? []) {
    for (const c of p.checks) {
      if ((c.value === "todo" || c.value === "watch") && !(skipBuild && BUILD_CHECKS.includes(c.name))) {
        rows.push({ kind: "check", key: `c/${p.namespace}/${p.name}/${c.name}`, level: c.value, namespace: p.namespace, name: p.name, title: p.title ?? p.name, c, tab: tabOf(c) });
      }
    }
  }
  // RFC 0019 §6.3: critical à faire, warning and unknown à surveiller
  // (`info` never comes); the platform's under « plateforme » only.
  rows.push(...alertRows(blocks, false));
  for (const id of blocks?.alerts.silent ?? []) {
    rows.push({ kind: "source", key: `s/${id}`, level: "watch", id });
  }
  // Stable: within a level, workspaces, then CI, then checks.
  return rows.sort((a, b) => Number(a.level === "watch") - Number(b.level === "watch"));
}

export function countLevels(rows: readonly QueueRow[]): { todo: number; watch: number } {
  const todo = rows.filter((r) => r.level === "todo").length;
  return { todo, watch: rows.length - todo };
}

/** The alert rows of the blocks: the teams' (`platform` false) or the platform's. */
export function alertRows(blocks: HomeBlocks | undefined, platform: boolean): QueueRow[] {
  return (blocks?.alerts.items ?? [])
    .filter((a) => (a.team == null) === platform && a.alert.severity !== "info")
    .map((a) => ({
      kind: "alert",
      key: `a/${a.namespace}/${a.name}/${a.alert.source}/${a.alert.name}`,
      level: a.alert.severity === "critical" ? "todo" : "watch",
      a,
    }));
}

/** The team of a project's row: its namespace `team-<team>` (the platform's convention). */
export function teamOf(row: QueueRow): string | undefined {
  if (row.kind === "alert") {
    return row.a.team ?? undefined;
  }
  const ns = row.kind === "ci" ? row.f.namespace : row.kind === "check" ? row.namespace : undefined;
  return ns?.startsWith("team-") === true ? ns.slice("team-".length) : ns;
}

/** The teams present in the rows, for the filter's options. */
export function teamsOf(rows: readonly QueueRow[]): string[] {
  return [...new Set(rows.map(teamOf).filter((t) => t !== undefined))].sort((a, b) => a.localeCompare(b));
}

/** A brick that asks for attention: Degraded or Missing is à faire, any other one à surveiller. */
export function brickRows(bricks: readonly Brick[]): QueueRow[] {
  return bricks
    .filter(needsAttention)
    .map((b) => ({
      kind: "brick",
      key: `b/${b.namespace}/${b.name}`,
      level: b.health === "Degraded" || b.health === "Missing" ? "todo" : "watch",
      b,
    }));
}

/** The rows under `filter`: the person's workspaces always; the bricks under « plateforme » only. */
export function filterQueue(rows: readonly QueueRow[], bricks: readonly Brick[], filter: TeamFilter, platform: readonly QueueRow[] = []): QueueRow[] {
  const workspaces = rows.filter((r) => r.kind === "workspace" || r.kind === "source");
  switch (filter.kind) {
    case "all":
      return [...rows];
    case "team":
      return rows.filter((r) => r.kind === "workspace" || teamOf(r) === filter.team);
    case "platform":
      return [...workspaces, ...brickRows(bricks), ...platform].sort((a, b) => Number(a.level === "watch") - Number(b.level === "watch"));
  }
}
