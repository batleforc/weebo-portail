// The health of a project (RFC 0008 §4.2): the count of the checks the
// viewer could read. « Inconnu » is no health value: counted apart, never
// as good.
import type { CheckState, ProjectCheck } from "./client";
import { messages } from "./messages";

export type Counts = Record<CheckState, number>;

export function countChecks(checks: readonly ProjectCheck[]): Counts {
  const counts: Counts = { todo: 0, watch: 0, unknown: 0, ok: 0 };
  for (const c of checks) {
    counts[c.value] += 1;
  }
  return counts;
}

const ORDER: Record<CheckState, number> = { todo: 0, watch: 1, unknown: 2, ok: 3 };

/** To do first, then to watch, unknown, good; by name within. */
export function sortChecks(checks: readonly ProjectCheck[]): ProjectCheck[] {
  return [...checks].sort((a, b) => ORDER[a.value] - ORDER[b.value] || a.name.localeCompare(b.name));
}

/** The sentence and the gesture of a check: the page's, from its name and reason. */
export function phraseOf(check: ProjectCheck): { text: string; gesture?: string } {
  const a = messages.checks.argocd;
  if (check.name === "argocd") {
    switch (check.reason) {
      case "Degraded":
        return a.degraded;
      case "OutOfSync":
        return a.outOfSync;
      case "NoAnswer":
        return a.noAnswer;
      case "SyncedHealthy":
        return a.ok;
    }
  }
  return { text: check.reason };
}
