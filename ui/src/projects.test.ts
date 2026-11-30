import { expect, test } from "vitest";
import type { ProjectSummary } from "./client";
import { shortCommit, sortProjects } from "./projects";

const p = (name: string, team: string, ready: boolean | null): ProjectSummary => ({
  namespace: `team-${team}`,
  name,
  team,
  ready,
  forges: [],
  shared: false,
  checks: [],
});

test("refused or pending projects come first, then by team and name", () => {
  const sorted = sortProjects([p("b", "weebo", true), p("a", "weebo", true), p("z", "weebo", false), p("c", "mobile", null)]);
  expect(sorted.map((x) => x.name)).toEqual(["c", "z", "a", "b"]);
});

test("a commit is shown short", () => {
  expect(shortCommit("a1b2c3d4e5f6")).toBe("a1b2c3d");
  expect(shortCommit(null)).toBeUndefined();
});
