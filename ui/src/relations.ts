// Who uses whom (RFC 0014 §4.2): the references a project's descriptor
// declares, and the bricks the cluster knows it in (its facets), resolved
// here against the lists the viewer already read, and nowhere else
// (threat T1). No request is made to resolve: a project the viewer cannot
// read and one that does not exist give the same « non résolue ». An `href`
// only ever comes from a listed project or brick, never from a
// reference's text.
import type { Brick, ProjectRelation, ProjectSummary } from "./client";

/** Declared in a `catalog-info.yaml` (`dependsOn`, `consumesApi`), or known of the cluster (a facet). */
export type Relation = "dependsOn" | "consumesApi" | "deployedBy" | "objectsIn";

export type Target =
  | { kind: "project"; project: ProjectSummary }
  | { kind: "brick"; brick: Brick }
  /** A facet's source with no readable brick of that name. */
  | { kind: "source"; name: string }
  | { kind: "unresolved"; written: string };

/** Who declares: a project by its `catalog-info.yaml` (RFC 0014), a brick by its Application's annotation (RFC 0016). */
export type Declarer = ProjectSummary | Brick;

/** A brick, not a project: only a brick has an owner. */
export function isBrick(d: Declarer): d is Brick {
  return "owner" in d;
}

export type Edge = { from: Declarer; type: Relation; /** The API, for `consumesApi`. */ api?: string; target: Target };

const same = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

/** Declared by a team, drawn solid; the others are known of the cluster, dashed. */
export function declared(e: Edge): boolean {
  return e.type === "dependsOn" || e.type === "consumesApi";
}

/** A reference as its team wrote it: `team/name`, or `name`. */
export function written(r: ProjectRelation): string {
  return r.team == null ? r.name : `${r.team}/${r.name}`;
}

/** Whether `p` provides the API `name`: declared, or a `kind: API` of its descriptor. */
function provides(p: ProjectSummary, name: string): boolean {
  return (p.apis ?? []).some((a) => same(a, name)) || (p.relations ?? []).some((r) => r.type === "providesApi" && same(r.name, name));
}

function targets(from: Declarer, r: ProjectRelation, projects: readonly ProjectSummary[], bricks: readonly Brick[]): Target[] {
  if (r.kind === "resource") {
    const b = bricks.find((x) => x !== from && same(x.name, r.name));
    return b === undefined ? [] : [{ kind: "brick", brick: b }];
  }
  // A brick belongs to no team: its component references name theirs.
  const team = r.team ?? (isBrick(from) ? undefined : from.team);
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

/** Every use among `projects`: one edge per target, one « non résolue » when none; a facet's source once. */
export function resolve(projects: readonly ProjectSummary[], bricks: readonly Brick[]): Edge[] {
  const edges: Edge[] = [];
  const declarers: Declarer[] = [...projects, ...bricks];
  for (const from of declarers) {
    for (const r of from.relations ?? []) {
      // What it provides is said in its Interfaces, not as a use.
      if (r.type === "providesApi") {
        continue;
      }
      const found = targets(from, r, projects, bricks);
      const all: Target[] = found.length > 0 ? found : [{ kind: "unresolved", written: written(r) }];
      const type = r.type;
      edges.push(...all.map((target) => (type === "consumesApi" ? { from, type, api: r.name, target } : { from, type, target })));
    }
    // Several Applications in one source are one link to it.
    const sources = new Set((isBrick(from) ? [] : (from.facets ?? [])).map((f) => f.source));
    for (const source of sources) {
      const brick = bricks.find((b) => same(b.name, source));
      edges.push({
        from,
        type: source === "argocd" ? "deployedBy" : "objectsIn",
        target: brick === undefined ? { kind: "source", name: source } : { kind: "brick", brick },
      });
    }
  }
  return edges;
}

/** The edges `d` declares or is known by. */
export function uses(d: Declarer, edges: readonly Edge[]): Edge[] {
  return edges.filter((e) => e.from === d);
}

/** The edges that lead to `d`: only from what the viewer lists. */
export function usedBy(d: Declarer, edges: readonly Edge[]): Edge[] {
  return edges.filter((e) => (e.target.kind === "project" && e.target.project === d) || (e.target.kind === "brick" && e.target.brick === d));
}
