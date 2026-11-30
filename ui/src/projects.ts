import type { ProjectLocation, ProjectSummary, ProjectTechnology } from "./client";
import { messages } from "./messages";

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
