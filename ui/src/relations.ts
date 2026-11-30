// Who uses whom (RFC 0014 §4.2): the references a project's descriptor
// declares, resolved here against the lists the viewer already read, and
// nowhere else (threat T1). No request is made to resolve: a project the
// viewer cannot read and one that does not exist give the same « non
// résolue ». An `href` only ever comes from a listed project or brick,
// never from a reference's text.
import type { Brick, ProjectRelation, ProjectSummary } from "./client";

export type Target =
  | { kind: "project"; project: ProjectSummary }
  | { kind: "brick"; brick: Brick }
  | { kind: "unresolved"; written: string };

export type Edge = { from: ProjectSummary; relation: ProjectRelation; target: Target };

const same = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

/** A reference as its team wrote it: `team/name`, or `name`. */
export function written(r: ProjectRelation): string {
  return r.team == null ? r.name : `${r.team}/${r.name}`;
}

/** Whether `p` provides the API `name`: declared, or a `kind: API` of its descriptor. */
function provides(p: ProjectSummary, name: string): boolean {
  return (p.apis ?? []).some((a) => same(a, name)) || (p.relations ?? []).some((r) => r.type === "providesApi" && same(r.name, name));
}

function targets(from: ProjectSummary, r: ProjectRelation, projects: readonly ProjectSummary[], bricks: readonly Brick[]): Target[] {
  if (r.kind === "resource") {
    const b = bricks.find((x) => same(x.name, r.name));
    return b === undefined ? [] : [{ kind: "brick", brick: b }];
  }
  const team = r.team ?? from.team;
  const found = projects.filter(
    (p) =>
      p !== from &&
      team != null &&
      p.team != null &&
      same(p.team, team) &&
      (r.kind === "api" ? provides(p, r.name) : same(p.name, r.name) || (p.descriptorName != null && same(p.descriptorName, r.name))),
  );
  return found.map((project) => ({ kind: "project", project }));
}

/** Every declared use among `projects`: one edge per target, one « non résolue » when none. */
export function resolve(projects: readonly ProjectSummary[], bricks: readonly Brick[]): Edge[] {
  const edges: Edge[] = [];
  for (const from of projects) {
    for (const relation of from.relations ?? []) {
      // What it provides is said in its Interfaces, not as a use.
      if (relation.type === "providesApi") {
        continue;
      }
      const found = targets(from, relation, projects, bricks);
      const all: Target[] = found.length > 0 ? found : [{ kind: "unresolved", written: written(relation) }];
      edges.push(...all.map((target) => ({ from, relation, target })));
    }
  }
  return edges;
}

/** The edges `project` declares. */
export function uses(project: ProjectSummary, edges: readonly Edge[]): Edge[] {
  return edges.filter((e) => e.from === project);
}

/** The edges that lead to `project`: only from projects the viewer lists. */
export function usedBy(project: ProjectSummary, edges: readonly Edge[]): Edge[] {
  return edges.filter((e) => e.target.kind === "project" && e.target.project === project);
}
