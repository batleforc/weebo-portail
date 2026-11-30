// Who uses whom (RFC 0014 §4.2): the references a project's descriptor
// declares, and the bricks the cluster knows it in (its facets), resolved
// here against the lists the viewer already read, and nowhere else
// (threat T1). No request is made to resolve: a project the viewer cannot
// read and one that does not exist give the same « non résolue ». An `href`
// only ever comes from a listed project or brick, never from a
// reference's text.
import type { Brick, ProjectRelation, ProjectSummary, Workspace, WorkspaceList } from "./client";

/**
 * Declared in a `catalog-info.yaml` or an Application's annotation
 * (`dependsOn`, `consumesApi`), or known of the cluster: a facet, or what a
 * workspace of the viewer runs on (RFC 0016: `hostedBy`, `image`, `mirror`).
 */
export type Relation = "dependsOn" | "consumesApi" | "deployedBy" | "objectsIn" | "hostedBy" | "image" | "mirror";

export type Target =
  | { kind: "project"; project: ProjectSummary }
  | { kind: "brick"; brick: Brick }
  /** A facet's source with no readable brick of that name. */
  | { kind: "source"; name: string }
  | { kind: "unresolved"; written: string };

/**
 * Who declares: a project by its `catalog-info.yaml` (RFC 0014), a brick by
 * its Application's annotation, a workspace of the viewer by what it runs
 * on (RFC 0016).
 */
export type Declarer = ProjectSummary | Brick | Workspace;

/** A brick: only a brick has an owner. */
export function isBrick(d: Declarer): d is Brick {
  return "owner" in d;
}

/** A workspace: only a workspace has a way to open it. */
export function isWorkspace(d: Declarer): d is Workspace {
  return "open" in d;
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
  const team = r.team ?? (isBrick(from) || isWorkspace(from) ? undefined : from.team);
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
export function resolve(projects: readonly ProjectSummary[], bricks: readonly Brick[], workspaces?: WorkspaceList): Edge[] {
  const edges: Edge[] = [];
  const declarers: (ProjectSummary | Brick)[] = [...projects, ...bricks];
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
    const sources = new Set((isBrick(from) || isWorkspace(from) ? [] : (from.facets ?? [])).map((f) => f.source));
    for (const source of sources) {
      const brick = bricks.find((b) => same(b.name, source));
      edges.push({
        from,
        type: source === "argocd" ? "deployedBy" : "objectsIn",
        target: brick === undefined ? { kind: "source", name: source } : { kind: "brick", brick },
      });
    }
  }
  edges.push(...workspaceEdges(workspaces, projects, bricks));
  return edges;
}

/** `registry.internal:5000/weebo/weebodevimage` → `weebo/weebodevimage`: the path after a registry host. */
function imagePath(image: string): string {
  const [first = "", ...rest] = image.split("/");
  return rest.length > 0 && /[.:]/.test(first) ? rest.join("/") : image;
}

/**
 * RFC 0016 §4.2: each workspace of the viewer, hosted by `hostBrick`, built
 * on the project whose `angos` facet holds its image, using `mirrorBrick`
 * when the hardening mounted its configuration. Only the viewer's list is
 * read (threat T1); a link not configured or not known is left out.
 */
function workspaceEdges(list: WorkspaceList | undefined, projects: readonly ProjectSummary[], bricks: readonly Brick[]): Edge[] {
  const edges: Edge[] = [];
  const brick = (name: string): Target => {
    const b = bricks.find((x) => same(x.name, name));
    return b === undefined ? { kind: "unresolved", written: name } : { kind: "brick", brick: b };
  };
  for (const from of list?.items ?? []) {
    if (list?.hostBrick != null) {
      edges.push({ from, type: "hostedBy", target: brick(list.hostBrick) });
    }
    if (from.image != null) {
      const path = imagePath(from.image);
      const project = projects.find((p) => (p.facets ?? []).some((f) => f.source === "angos" && same(f.name, path)));
      edges.push({ from, type: "image", target: project === undefined ? { kind: "unresolved", written: from.image } : { kind: "project", project } });
    }
    if (from.mirror && list?.mirrorBrick != null) {
      edges.push({ from, type: "mirror", target: brick(list.mirrorBrick) });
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
