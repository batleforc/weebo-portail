// The graph's layout (RFC 0014 §5.3), computed in the browser on hostile
// data (threat T10): self-loops dropped, cycles broken by an iterative
// depth-first walk (a back edge is kept, reversed, and said so), ranks by
// Kahn's algorithm (12 at most, the rest in the last one), each rank
// ordered by the barycentre of its predecessors in one pass. No recursion;
// linear in nodes and edges but for one sort per rank.

/** Most ranks drawn; deeper nodes share the last one. */
export const MAX_RANKS = 12;

export type Placed = {
  /** Per node, by index: its column and its row in that column. */
  rank: number[];
  order: number[];
  /** Ranks used. */
  ranks: number;
  /** The edges drawn, self-loops gone; `reversed`: a cycle's back edge, drawn the other way. */
  edges: { from: number; to: number; reversed: boolean }[];
};

export function layout(nodes: number, input: readonly { from: number; to: number }[]): Placed {
  const edges = input.filter((e) => e.from !== e.to && e.from < nodes && e.to < nodes).map((e) => ({ ...e, reversed: false }));
  const out: number[][] = Array.from({ length: nodes }, () => []);
  edges.forEach((e, i) => out[e.from]?.push(i));

  // 0 unseen, 1 on the walk's path, 2 done: an edge to a node on the path closes a cycle.
  const colour = new Uint8Array(nodes);
  for (let root = 0; root < nodes; root++) {
    if (colour[root] !== 0) {
      continue;
    }
    const stack: [number, number][] = [[root, 0]];
    colour[root] = 1;
    while (stack.length > 0) {
      const top = stack[stack.length - 1];
      if (top === undefined) {
        break;
      }
      const [u, next] = top;
      const list = out[u] ?? [];
      if (next >= list.length) {
        colour[u] = 2;
        stack.pop();
        continue;
      }
      top[1] = next + 1;
      const e = edges[list[next] ?? -1];
      if (e === undefined) {
        continue;
      }
      if (colour[e.to] === 1) {
        e.reversed = true;
      } else if (colour[e.to] === 0) {
        colour[e.to] = 1;
        stack.push([e.to, 0]);
      }
    }
  }

  // Kahn on the acyclic graph: a node's rank is one past its deepest predecessor.
  const tail = (e: { from: number; to: number; reversed: boolean }): [number, number] => (e.reversed ? [e.to, e.from] : [e.from, e.to]);
  const succ: number[][] = Array.from({ length: nodes }, () => []);
  const indeg = new Uint32Array(nodes);
  for (const e of edges) {
    const [a, b] = tail(e);
    succ[a]?.push(b);
    indeg[b] = (indeg[b] ?? 0) + 1;
  }
  const rank = new Array<number>(nodes).fill(0);
  const queue: number[] = [];
  for (let v = 0; v < nodes; v++) {
    if (indeg[v] === 0) {
      queue.push(v);
    }
  }
  for (let head = 0; head < queue.length; head++) {
    const u = queue[head] ?? 0;
    for (const v of succ[u] ?? []) {
      rank[v] = Math.min(MAX_RANKS - 1, Math.max(rank[v] ?? 0, (rank[u] ?? 0) + 1));
      indeg[v] = (indeg[v] ?? 1) - 1;
      if (indeg[v] === 0) {
        queue.push(v);
      }
    }
  }

  // One barycentre pass, rank by rank: a node sits near its predecessors; without any, it keeps its input order.
  const ranks = nodes === 0 ? 0 : rank.reduce((m, r) => Math.max(m, r), 0) + 1;
  const byRank: number[][] = Array.from({ length: ranks }, () => []);
  rank.forEach((r, v) => byRank[r]?.push(v));
  const pred: number[][] = Array.from({ length: nodes }, () => []);
  for (const e of edges) {
    const [a, b] = tail(e);
    pred[b]?.push(a);
  }
  const order = new Array<number>(nodes).fill(0);
  for (const column of byRank) {
    const weight = (v: number): number => {
      const before = (pred[v] ?? []).filter((p) => (rank[p] ?? 0) < (rank[v] ?? 0));
      return before.length === 0 ? Number.POSITIVE_INFINITY : before.reduce((s, p) => s + (order[p] ?? 0), 0) / before.length;
    };
    const w = new Map(column.map((v) => [v, weight(v)]));
    column.sort((a, b) => (w.get(a) ?? 0) - (w.get(b) ?? 0) || a - b);
    column.forEach((v, i) => {
      order[v] = i;
    });
  }
  return { rank, order, ranks, edges };
}
