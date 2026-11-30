import { expect, test } from "vitest";
import { MAX_RANKS, layout } from "./layout";

test("a chain is laid out left to right, a node beside its predecessors", () => {
  const l = layout(4, [
    { from: 0, to: 1 },
    { from: 1, to: 2 },
    { from: 3, to: 2 },
  ]);
  expect(l.rank).toEqual([0, 1, 2, 0]);
  expect(l.ranks).toBe(3);
  expect(l.edges.every((e) => !e.reversed)).toBe(true);
});

test("a self-loop is dropped and a cycle is broken by one reversed edge", () => {
  const l = layout(3, [
    { from: 0, to: 0 },
    { from: 0, to: 1 },
    { from: 1, to: 2 },
    { from: 2, to: 0 },
  ]);
  expect(l.edges).toHaveLength(3);
  expect(l.edges.filter((e) => e.reversed)).toEqual([{ from: 2, to: 0, reversed: true }]);
  expect(l.rank).toEqual([0, 1, 2]);
});

test("a chain deeper than 12 shares the last rank", () => {
  const n = 20;
  const l = layout(
    n,
    Array.from({ length: n - 1 }, (_, i) => ({ from: i, to: i + 1 })),
  );
  expect(l.ranks).toBe(MAX_RANKS);
  expect(Math.max(...l.rank)).toBe(MAX_RANKS - 1);
});

test("layout_of_a_complete_graph_of_200_nodes_is_fast (T10)", () => {
  const n = 200;
  const edges: { from: number; to: number }[] = [];
  for (let a = 0; a < n; a++) {
    for (let b = 0; b < n; b++) {
      edges.push({ from: a, to: b });
    }
  }
  const start = performance.now();
  const l = layout(n, edges);
  expect(performance.now() - start).toBeLessThan(100);
  expect(l.rank).toHaveLength(n);
  expect(l.edges).toHaveLength(n * (n - 1));
  // Every edge left once the back edges are turned: an acyclic drawing.
  expect(l.edges.every((e) => (e.reversed ? (l.rank[e.to] ?? 0) <= (l.rank[e.from] ?? 0) : (l.rank[e.from] ?? 0) <= (l.rank[e.to] ?? 0)))).toBe(true);
});
