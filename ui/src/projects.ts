import type { ProjectSummary } from "./client";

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
