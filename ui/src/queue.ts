// « Ce qui bloque » (RFC 0013 phase 2): one list of what asks for a gesture,
// my workspaces, the failing CI and the checks on my projects, à faire
// before à surveiller. Pure: the table, the home page's verdict and the
// bay's count read the same rows, so they never disagree.
import type { FailingCi, HomeBlocks, ProjectCheck, Workspace } from "./client";
import { BUILD_CHECKS, OPERATIONS_CHECKS, diagnosticOf, phraseOf, sortChecks } from "./health";
import type { Tab } from "./route";

export type Level = "todo" | "watch";

export type QueueRow =
  | { kind: "workspace"; key: string; level: Level; w: Workspace; headline: string; rest: string[] }
  | { kind: "ci"; key: string; level: "todo"; f: FailingCi }
  | { kind: "check"; key: string; level: Level; namespace: string; name: string; title: string; c: ProjectCheck; tab: Tab };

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
  // Stable: within a level, workspaces, then CI, then checks.
  return rows.sort((a, b) => Number(a.level === "watch") - Number(b.level === "watch"));
}

export function countLevels(rows: readonly QueueRow[]): { todo: number; watch: number } {
  const todo = rows.filter((r) => r.level === "todo").length;
  return { todo, watch: rows.length - todo };
}
