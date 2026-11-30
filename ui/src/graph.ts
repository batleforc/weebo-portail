// The Graphe pages' model (RFC 0015 §4.2): the overview, one node per team
// or system with its relations counted, and the view centred on a project
// or a brick, bounded per column; both from the edges of `relations.ts`,
// and the rows of their Tableau view. Pure: the drawings and the tables
// always say the same thing, and none of it asks anything of the network.
import { needsAttention } from "./bricks";
import { buildMark, codeMark, deployMark, isMine, type Mark } from "./catalogue";
import type { Brick, ProjectSummary, Workspace, WorkspaceState } from "./client";
import { messages } from "./messages";
import { type Declarer, type Edge, declared, isBrick, isWorkspace } from "./relations";
import { brickHref, egoHref, graphHref, projectHref, workspaceHref, workspacesHref, type GraphBy } from "./route";

/** Most nodes per column of the centred view (RFC 0015 decision 4). */
export const MAX_SIDE = 24;

export type Nature = "project" | "brick" | "source" | "group" | "workspace";
/** A node's state: `todo` and `watch` ask for something, `none` was not judged. */
export type State = "todo" | "watch" | "ok" | "none" | "refused";

/** `word`: a state said in its own words (a workspace's « actif »), else the state's. */
export type GraphNode = { key: string; label: string; nature: Nature; state: State; href?: string | undefined; word?: string };

const WORST: readonly Mark[] = ["todo", "watch", "ok"];
const RANK: Record<State | "unresolved", number> = { refused: 0, todo: 1, watch: 2, unresolved: 3, none: 4, ok: 5 };

/** A project's state in one word: refused or pending first, else the worst of its dimensions. */
export function projectState(p: ProjectSummary): State {
  if (p.ready !== true) {
    return "refused";
  }
  const marks = [codeMark(p), deployMark(p), buildMark(p)];
  return WORST.find((m) => marks.includes(m)) ?? "none";
}

/** Another team's project is `team/name`: a bounded alphabet, never its free title (T2 of RFC 0014). */
export function projectLabel(p: ProjectSummary): string {
  return isMine(p) || p.team == null ? p.name : `${p.team}/${p.name}`;
}

function projectNode(p: ProjectSummary): GraphNode {
  return { key: `p:${p.namespace}/${p.name}`, label: projectLabel(p), nature: "project", state: projectState(p), href: projectHref(p.namespace, p.name) };
}

function brickNode(b: Brick): GraphNode {
  return { key: `b:${b.namespace}/${b.name}`, label: b.title, nature: "brick", state: needsAttention(b) ? "watch" : "ok", href: brickHref(b.namespace, b.name) };
}

/** The key of the overview's « Mes workspaces » group. */
export const WORKSPACES_GROUP = "g:@workspaces";

/** A workspace's state as the graph colours it; its word stays the dashboard's. */
const WORKSPACE_STATE: Record<WorkspaceState, State> = { failed: "todo", starting: "watch", stopping: "watch", running: "ok", stopped: "none", unknown: "none" };

function workspaceNode(w: Workspace): GraphNode {
  return { key: `w:${w.name}`, label: w.name, nature: "workspace", state: WORKSPACE_STATE[w.state], word: messages.dashboard.state[w.state], href: workspaceHref(w.name) };
}

/** Who declares an edge, as a node: a project, a brick or a workspace (RFC 0016). */
function declarerNode(d: Declarer): GraphNode {
  if (isWorkspace(d)) {
    return workspaceNode(d);
  }
  return isBrick(d) ? brickNode(d) : projectNode(d);
}

/** A declarer's name in words: a project as `projectLabel`, a brick by its title, a workspace by its name. */
export function declarerLabel(d: Declarer): string {
  if (isWorkspace(d)) {
    return d.name;
  }
  return isBrick(d) ? d.title : projectLabel(d);
}

/** Where an edge leads, as a node; `undefined` for a reference that does not resolve. */
function targetNode(e: Edge): GraphNode | undefined {
  const t = e.target;
  switch (t.kind) {
    case "project":
      return projectNode(t.project);
    case "brick":
      return brickNode(t.brick);
    case "source":
      return { key: `s:${t.name}`, label: t.name, nature: "source", state: "none" };
    case "unresolved":
      return undefined;
  }
}

const worst = (states: readonly State[]): State => [...states].sort((a, b) => RANK[a] - RANK[b])[0] ?? "none";

// --- The overview -----------------------------------------------------------

/** The group a project belongs to: its team, or its `system`; a named group when it has none. */
export function groupOf(p: ProjectSummary, by: GraphBy): string {
  return (by === "team" ? p.team : p.system) ?? "";
}

export type GroupNode = GraphNode & {
  /** Projects in the group; relations between two of them; those asking for something. */
  projects: number;
  internal: number;
  action: number;
};

export type Overview = {
  nodes: GroupNode[];
  /** One link per (group, target, declared or not), with the relations it sums up. */
  links: { from: number; to: number; count: number; declared: boolean }[];
  relations: number;
  unresolved: number;
};

export function overview(projects: readonly ProjectSummary[], edges: readonly Edge[], by: GraphBy): Overview {
  const nodes: GroupNode[] = [];
  const index = new Map<string, number>();
  const add = (n: GroupNode): number => {
    const at = index.get(n.key);
    if (at !== undefined) {
      return at;
    }
    nodes.push(n);
    index.set(n.key, nodes.length - 1);
    return nodes.length - 1;
  };
  const groupNode = (g: string): GroupNode => ({
    key: `g:${g}`,
    label: g,
    nature: "group",
    state: "none",
    projects: 0,
    internal: 0,
    action: 0,
    // The group without a team or system has no address of its own to filter on.
    ...(g === "" ? {} : { href: graphHref("table", by, g) }),
  });
  // Every group, related or not: there are few, and a quiet one is worth seeing.
  const members = new Map<string, State[]>();
  for (const p of projects) {
    const g = groupOf(p, by);
    members.set(g, [...(members.get(g) ?? []), projectState(p)]);
  }
  // By name, the group without one last.
  const groups = [...members].sort(([a], [b]) => Number(a === "") - Number(b === "") || a.localeCompare(b));
  for (const [g, states] of groups) {
    const n = nodes[add(groupNode(g))];
    if (n !== undefined) {
      n.projects = states.length;
      n.action = states.filter((s) => RANK[s] < RANK.unresolved).length;
      n.state = worst(states);
    }
  }
  const counted = new Map<string, { from: number; to: number; count: number; declared: boolean }>();
  let unresolved = 0;
  // The viewer's workspaces as one group, counted and said in their own
  // words (never « projets »), the worst state first: it leads to their list.
  const mine = [...new Set(edges.map((e) => e.from).filter(isWorkspace))];
  const states = mine.map((w) => WORKSPACE_STATE[w.state]);
  const action = states.filter((x) => RANK[x] < RANK.unresolved).length;
  const workspacesGroup = (): GroupNode => ({
    key: WORKSPACES_GROUP,
    label: messages.graph.myWorkspaces,
    nature: "group",
    state: worst(states),
    word: messages.graph.workspacesDetail(mine.length, action),
    projects: mine.length,
    internal: 0,
    action,
    href: workspacesHref(),
  });
  const brickNodeOf = (b: Brick): number => add({ ...brickNode(b), href: egoHref("brick", b.namespace, b.name), projects: 0, internal: 0, action: 0 });
  for (const e of edges) {
    // A brick that declares is its own node; a project, its group; a workspace, « Mes workspaces ».
    const from = isWorkspace(e.from) ? add(workspacesGroup()) : isBrick(e.from) ? brickNodeOf(e.from) : add(groupNode(groupOf(e.from, by)));
    const t = targetNode(e);
    if (t === undefined) {
      unresolved += 1;
      continue;
    }
    if (!isBrick(e.from) && !isWorkspace(e.from) && e.target.kind === "project" && groupOf(e.target.project, by) === groupOf(e.from, by)) {
      const n = nodes[from];
      if (n !== undefined) {
        n.internal += 1;
      }
      continue;
    }
    const to =
      e.target.kind === "project"
        ? add(groupNode(groupOf(e.target.project, by)))
        : e.target.kind === "brick"
          ? brickNodeOf(e.target.brick)
          : add({ ...t, projects: 0, internal: 0, action: 0 });
    const key = `${String(from)}>${String(to)}>${String(declared(e))}`;
    const link = counted.get(key) ?? { from, to, count: 0, declared: declared(e) };
    link.count += 1;
    counted.set(key, link);
  }
  return { nodes, links: [...counted.values()], relations: edges.length, unresolved };
}

// --- The centred view -------------------------------------------------------

export type Column = { side: "left" | "right"; level: 1 | 2; nodes: GraphNode[]; more: number };

export type Ego = {
  centre: GraphNode;
  /** In drawing order: left level 2, left level 1, right level 1, right level 2. */
  columns: Column[];
  /** Lines between drawn nodes, by key. */
  links: { from: string; to: string; declared: boolean; edge: Edge }[];
  /** The centre's references that do not resolve, listed under the drawing. */
  unresolved: Edge[];
};

/** What a centred view is about: a listed project, or a read brick. */
export type Centre = { kind: "project"; project: ProjectSummary } | { kind: "brick"; brick: Brick } | { kind: "workspace"; workspace: Workspace };

/** The object a centre stands for, as the lists hold it. */
function centreOf(c: Centre): Declarer {
  switch (c.kind) {
    case "project":
      return c.project;
    case "brick":
      return c.brick;
    case "workspace":
      return c.workspace;
  }
}

/** The first `MAX_SIDE` by state then name, and how many are left out. */
function bounded(found: Map<string, GraphNode>): { nodes: GraphNode[]; more: number } {
  const all = [...found.values()].sort((a, b) => RANK[a.state] - RANK[b.state] || a.label.localeCompare(b.label));
  return { nodes: all.slice(0, MAX_SIDE), more: Math.max(0, all.length - MAX_SIDE) };
}

/**
 * The view centred on `centre` (RFC 0015 §4.2): who uses it on the left,
 * what it uses on the right, `depth` levels (1 or 2), each column bounded.
 * A breadth-first walk over the edges already resolved: linear, no request.
 */
export function ego(centre: Centre, edges: readonly Edge[], depth: 1 | 2): Ego {
  // The centre opens its card: the node's own link.
  const centreNode = declarerNode(centreOf(centre));
  const placed = new Set<string>([centreNode.key]);
  const links: Ego["links"] = [];
  const columns: Column[] = [];
  let left = new Set<string>([centreNode.key]);
  let right = new Set<string>([centreNode.key]);
  for (const level of depth === 2 ? ([1, 2] as const) : ([1] as const)) {
    const users = new Map<string, GraphNode>();
    const used = new Map<string, GraphNode>();
    const pending: Ego["links"] = [];
    for (const e of edges) {
      const t = targetNode(e);
      if (t === undefined) {
        continue;
      }
      const from = declarerNode(e.from);
      if (left.has(t.key) && !placed.has(from.key)) {
        users.set(from.key, { ...from, href: egoOf(e.from) });
        pending.push({ from: from.key, to: t.key, declared: declared(e), edge: e });
      }
      if (right.has(from.key) && !placed.has(t.key)) {
        used.set(t.key, { ...t, href: egoOfTarget(e) });
        pending.push({ from: from.key, to: t.key, declared: declared(e), edge: e });
      }
    }
    // A project that both uses the centre and is used by it is drawn once, among its users.
    for (const k of users.keys()) {
      used.delete(k);
    }
    const l = bounded(users);
    const r = bounded(used);
    const drawn = new Set([...l.nodes, ...r.nodes].map((n) => n.key));
    for (const n of drawn) {
      placed.add(n);
    }
    links.push(...pending.filter((k) => (drawn.has(k.from) || placed.has(k.from)) && (drawn.has(k.to) || placed.has(k.to))));
    columns.push({ side: "left", level, ...l }, { side: "right", level, ...r });
    left = new Set(l.nodes.map((n) => n.key));
    // Projects and bricks declare what they use; a source does not.
    right = new Set(r.nodes.filter((n) => n.nature === "project" || n.nature === "brick").map((n) => n.key));
  }
  const order = (x: Column): number => (x.side === "left" ? -x.level : x.level);
  return {
    centre: centreNode,
    columns: columns.sort((a, b) => order(a) - order(b)),
    links,
    unresolved: edges.filter((e) => e.from === centreOf(centre) && e.target.kind === "unresolved"),
  };
}

/** A neighbour's link recentres on it. */
function egoOf(d: Declarer): string {
  if (isWorkspace(d)) {
    return egoHref("workspace", "", d.name);
  }
  return egoHref(isBrick(d) ? "brick" : "project", d.namespace, d.name);
}

function egoOfTarget(e: Edge): string | undefined {
  const t = e.target;
  if (t.kind === "project") {
    return egoHref("project", t.project.namespace, t.project.name);
  }
  return t.kind === "brick" ? egoHref("brick", t.brick.namespace, t.brick.name) : undefined;
}

/** Whether an edge touches the centre: the table of a centred view. */
export function touchesCentre(e: Edge, centre: Centre): boolean {
  const c = centreOf(centre);
  if (e.from === c) {
    return true;
  }
  return (e.target.kind === "project" && e.target.project === c) || (e.target.kind === "brick" && isBrick(c) && e.target.brick.namespace === c.namespace && e.target.brick.name === c.name);
}

/** Whether an edge touches a group of the overview: its declarer, or a project it leads to. */
export function touchesGroup(e: Edge, by: GraphBy, group: string): boolean {
  return (!isBrick(e.from) && !isWorkspace(e.from) && groupOf(e.from, by) === group) || (e.target.kind === "project" && groupOf(e.target.project, by) === group);
}

// --- Words ------------------------------------------------------------------

/** A node's state in words: a project's, or a brick's. */
export function stateWord(n: GraphNode): string {
  if (n.word !== undefined) {
    return n.word;
  }
  return (n.nature === "brick" || n.nature === "source" ? messages.graph.brickStates : messages.graph.states)[n.state];
}

export function relationWord(e: Edge): string {
  return e.type === "consumesApi" && e.api !== undefined ? messages.graph.consumesApi(e.api) : messages.graph.relation[e.type];
}

/** `À faire` in pattern, word and hue, as the catalogue's rows (Three Channel). */
export const KIND: Record<State, "attention" | "stale" | "ok" | undefined> = { todo: "attention", refused: "attention", watch: "stale", ok: "ok", none: undefined };

// --- The Tableau view -------------------------------------------------------

/** One row of a Tableau view: the edges, unresolved ones included. */
export type Row = { edge: Edge; from: GraphNode; to: GraphNode | undefined };

export function rowsOf(edges: readonly Edge[], keep: (e: Edge) => boolean = () => true): Row[] {
  return edges.filter(keep).map((edge) => ({ edge, from: declarerNode(edge.from), to: targetNode(edge) }));
}

/** The order of « État, urgents d'abord »: the target's state; an unresolved reference after what to watch. */
export function rowRank(r: Row): number {
  return RANK[r.to?.state ?? "unresolved"];
}

/** A row asks for something when its target does, or does not resolve. */
export function rowAction(r: Row): boolean {
  return rowRank(r) <= RANK.unresolved;
}
