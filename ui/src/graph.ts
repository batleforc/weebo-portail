// The Graphe page's model (RFC 0014 §4.2): which nodes are drawn, what each
// says of its state, the team filter, and the rows of the Tableau view.
// Pure, from the edges of `relations.ts`: the drawing and the table always
// say the same thing.
import { needsAttention } from "./bricks";
import { buildMark, codeMark, deployMark, isMine, type Mark } from "./catalogue";
import type { ProjectSummary } from "./client";
import type { Edge } from "./relations";
import { brickHref, projectHref } from "./route";

/** Past this, the drawing is not readable: the table only (§4.2). */
export const MAX_DRAWN = 150;

export type Nature = "project" | "brick" | "source";
/** A node's state: `todo` and `watch` ask for something, `none` was not judged. */
export type State = "todo" | "watch" | "ok" | "none" | "refused";

export type GraphNode = { key: string; label: string; nature: Nature; state: State; href?: string };
export type Link = { from: number; to: number; edge: Edge };

export type Graph = {
  nodes: GraphNode[];
  links: Link[];
  /** References with no target among what the viewer lists, listed under the drawing. */
  unresolved: Edge[];
  /** Projects listed that touch nothing: not drawn, counted. */
  alone: number;
};

const WORST: readonly Mark[] = ["todo", "watch", "ok"];

/** A project's state in one word: refused or pending first, else the worst of its dimensions. */
export function projectState(p: ProjectSummary): State {
  if (p.ready !== true) {
    return "refused";
  }
  const marks = [codeMark(p), deployMark(p), buildMark(p)];
  return WORST.find((m) => marks.includes(m)) ?? "none";
}

/** Another team's project is `team/name`: a bounded alphabet, never its free title (T2). */
export function projectLabel(p: ProjectSummary): string {
  return isMine(p) || p.team == null ? p.name : `${p.team}/${p.name}`;
}

function nodeOfTarget(e: Edge): GraphNode | undefined {
  const t = e.target;
  switch (t.kind) {
    case "project":
      return projectNode(t.project);
    case "brick":
      return { key: `b:${t.brick.namespace}/${t.brick.name}`, label: t.brick.title, nature: "brick", state: needsAttention(t.brick) ? "watch" : "ok", href: brickHref(t.brick.namespace, t.brick.name) };
    case "source":
      return { key: `s:${t.name}`, label: t.name, nature: "source", state: "none" };
    case "unresolved":
      return undefined;
  }
}

function projectNode(p: ProjectSummary): GraphNode {
  return { key: `p:${p.namespace}/${p.name}`, label: projectLabel(p), nature: "project", state: projectState(p), href: projectHref(p.namespace, p.name) };
}

/** Whether an edge touches `team`: its declarer, or a project it leads to. */
function touches(e: Edge, team: string): boolean {
  return e.from.team === team || (e.target.kind === "project" && e.target.project.team === team);
}

/**
 * The graph of `edges` among `projects`: with a team, its nodes and their
 * direct neighbours, so links between teams stay visible.
 */
export function graphOf(projects: readonly ProjectSummary[], edges: readonly Edge[], team?: string): Graph {
  const kept = team === undefined ? edges : edges.filter((e) => touches(e, team));
  const nodes: GraphNode[] = [];
  const index = new Map<string, number>();
  const add = (n: GraphNode): number => {
    const at = index.get(n.key);
    if (at !== undefined) {
      return at;
    }
    nodes.push(n);
    index.set(n.key, nodes.length - 1);
    return nodes.length - 1;
  };
  const links: Link[] = [];
  const unresolved: Edge[] = [];
  const touched = new Set<ProjectSummary>();
  for (const e of kept) {
    touched.add(e.from);
    const to = nodeOfTarget(e);
    if (to === undefined) {
      unresolved.push(e);
      continue;
    }
    if (e.target.kind === "project") {
      touched.add(e.target.project);
    }
    links.push({ from: add(projectNode(e.from)), to: add(to), edge: e });
  }
  const listed = team === undefined ? projects : projects.filter((p) => p.team === team);
  return { nodes, links, unresolved, alone: listed.filter((p) => !touched.has(p)).length };
}

/** One row of the Tableau view: the same edges, unresolved ones included. */
export type Row = { edge: Edge; from: GraphNode; to: GraphNode | undefined };

export function rowsOf(edges: readonly Edge[], team?: string): Row[] {
  return (team === undefined ? edges : edges.filter((e) => touches(e, team))).map((edge) => ({ edge, from: projectNode(edge.from), to: nodeOfTarget(edge) }));
}

const RANK: Record<State | "unresolved", number> = { refused: 0, todo: 1, watch: 2, unresolved: 3, none: 4, ok: 5 };

/** The order of « État, urgents d'abord »: the target's state; an unresolved reference after what to watch. */
export function rowRank(r: Row): number {
  return RANK[r.to?.state ?? "unresolved"];
}

/** A row asks for something when its target does, or does not resolve. */
export function rowAction(r: Row): boolean {
  return rowRank(r) <= RANK.unresolved;
}
