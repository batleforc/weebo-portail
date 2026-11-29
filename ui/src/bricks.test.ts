import { expect, test } from "vitest";
import { needsAttention, safeHref, sortBricks } from "./bricks";
import type { Brick } from "./client";

const b = (name: string, sync: string | null, health: string | null): Brick => ({ namespace: "catalog-public", name, title: name, owner: "o", sync, health });

test("only Synced and Healthy is quiet; unknown needs attention", () => {
  expect(needsAttention(b("a", "Synced", "Healthy"))).toBe(false);
  expect(needsAttention(b("a", "OutOfSync", "Healthy"))).toBe(true);
  expect(needsAttention(b("a", "Synced", "Degraded"))).toBe(true);
  expect(needsAttention(b("a", null, null))).toBe(true);
});

test("attention first, then by name", () => {
  const sorted = sortBricks([b("c", "Synced", "Healthy"), b("b", "OutOfSync", "Healthy"), b("a", "Synced", "Healthy")]);
  expect(sorted.map((x) => x.name)).toEqual(["b", "a", "c"]);
});

test("T9: only https links are followed", () => {
  expect(safeHref("https://argo.weebo.poc/x")).toBe("https://argo.weebo.poc/x");
  for (const bad of ["javascript:alert(1)", "http://x", "data:text/html,x", null, undefined]) {
    expect(safeHref(bad)).toBeUndefined();
  }
});
