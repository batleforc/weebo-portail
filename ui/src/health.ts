// The health of a project (RFC 0008 §4.2): the count of the checks the
// viewer could read. « Inconnu » is no health value: counted apart, never
// as good.
import type { CheckState, ProjectCheck, Workspace } from "./client";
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
  if (check.name === "objects") {
    switch (check.reason) {
      case "Failed":
        return messages.checks.objects.failed;
      case "Unknown":
        return messages.checks.objects.unknown;
      case "Ready":
        return messages.checks.objects.ready;
    }
  }
  if (check.name === "mirror") {
    switch (check.reason) {
      case "NotSameCommit":
        return messages.checks.mirror.behind;
      case "SameCommit":
        return messages.checks.mirror.ok;
    }
  }
  return codePhrase(check) ?? interfacePhrase(check) ?? buildPhrase(check) ?? workspacePhrase(check) ?? { text: check.reason };
}

/** Checks of the Interfaces tab (RFC 0008 phase 4), in the Component. */
export const INTERFACE_CHECKS: readonly string[] = ["api-spec", "api-exposure"];

/** `api-spec` and `api-exposure`. */
function interfacePhrase(check: ProjectCheck): { text: string; gesture?: string } | undefined {
  const i = messages.checks.interfaces;
  switch (`${check.name}/${check.reason}`) {
    case "api-spec/SpecUnreadable":
      return i.unreadable;
    case "api-spec/SpecNotRead":
      return i.notRead;
    case "api-spec/SpecReadable":
      return i.readable;
    case "api-exposure/NotExposed":
      return i.notExposed;
    case "api-exposure/NotDeclared":
      return i.notDeclared;
    case "api-exposure/Exposed":
      return i.exposed;
  }
  return undefined;
}

/** Checks of the Build tab (RFC 0008 §4.2): only in its own object. */
export const BUILD_CHECKS: readonly string[] = ["ci", "lint"];

/** `ci` and `lint` (RFC 0008 phase 3). */
function buildPhrase(check: ProjectCheck): { text: string; gesture?: string } | undefined {
  const b = messages.checks.build;
  switch (`${check.name}/${check.reason}`) {
    case "ci/Failing":
      return b.ciFailing;
    case "ci/Pending":
      return b.ciPending;
    case "ci/Passing":
      return b.ciPassing;
    case "lint/Failing":
      return b.lintFailing;
    case "lint/Passing":
      return b.lintPassing;
  }
  return undefined;
}

/** Checks of the Code tab (RFC 0008 §4.2); the others are Déploiement's. */
export const CODE_CHECKS: readonly string[] = ["mirror", "runtime-eol", "runtime-pinned", "branch-protection"];

/** The technologies checks (RFC 0008 phase 2). */
function codePhrase(check: ProjectCheck): { text: string; gesture?: string } | undefined {
  const e = messages.checks.runtimeEol;
  const p = messages.checks.runtimePinned;
  switch (`${check.name}/${check.reason}`) {
    case "runtime-eol/EolPastGrace":
      return e.pastGrace;
    case "runtime-eol/EolWithinGrace":
      return e.withinGrace;
    case "runtime-eol/Maintained":
      return e.maintained;
    case "runtime-eol/NoAnswer":
      return e.noAnswer;
    case "runtime-eol/UnknownVersion":
      return e.unknownVersion;
    case "runtime-pinned/Unpinned":
      return p.unpinned;
    case "runtime-pinned/Pinned":
      return p.pinned;
    case "branch-protection/Unprotected":
      return messages.checks.branchProtection.unprotected;
    case "branch-protection/Protected":
      return messages.checks.branchProtection.protected;
    case "branch-protection/NoAnswer":
      return messages.checks.branchProtection.noAnswer;
    case "runbook/RunbookMissing":
      return messages.checks.runbook.missing;
    case "runbook/RunbookDeclared":
      return messages.checks.runbook.declared;
  }
  return undefined;
}

/** Checks read in the Exploitation tab (RFC 0018 §4.2), written in the Component. */
export const OPERATIONS_CHECKS: readonly string[] = ["runbook"];

/** The personal checks of a workspace (RFC 0009 §4.2). */
function workspacePhrase(check: ProjectCheck): { text: string; gesture?: string } | undefined {
  const w = messages.checks.workspace;
  switch (`${check.name}/${check.reason}`) {
    case "workspace-failed/Failed":
      return w.failed;
    case "workspace-failed/NotFailed":
      return w.notFailed;
    case "workspace-dormant/Dormant":
      return w.dormant;
    case "workspace-dormant/NoDate":
      return w.noDate;
    case "workspace-dormant/Recent":
      return w.recent;
    case "workspace-dormant/NotStopped":
      return w.notStopped;
    case "workspace-contract/Outdated":
      return w.outdated;
    case "workspace-contract/Current":
      return w.current;
    case "workspace-contract/Unknown":
    case "workspace-contract/NotWritten":
      return w.contractUnknown;
    case "workspace-volume/AlmostFull":
      return w.almostFull;
    case "workspace-volume/Room":
      return w.room;
    case "workspace-volume/NoUsage":
      return w.noUsage;
  }
  return undefined;
}

/** A diagnostic's sentence and gesture; an unknown one says its (English) name. */
export function diagnosticOf(name: string): { text: string; gesture?: string; known: boolean } {
  return name === "volume-mount-failed" || name === "clone-volume-full"
    ? { ...messages.diagnostics[name], known: true }
    : { text: name, known: false };
}

/**
 * A stopped workspace has no pod, so no log: no « Vérifier le clone »
 * (RFC 0009 §4.2, V2). Read from its state: no pod is listed on display.
 */
export function hasPod(w: Workspace): boolean {
  return w.state !== "stopped";
}

/** The volume is past `volume_watch`: « Vérifier le clone » is put forward. */
export function volumeWatched(w: Workspace): boolean {
  return w.checks.some((c) => c.name === "workspace-volume" && c.value === "watch");
}
