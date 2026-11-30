import { expect, test } from "vitest";
import type { Brick, ProjectSummary } from "./client";
import { graphOf, projectState, rowAction, rowsOf } from "./graph";
import { resolve } from "./relations";

const p = (name: string, team: string, over: Partial<ProjectSummary> = {}): ProjectSummary => ({
  namespace: `team-${team}`,
  name,
  team,
  ready: true,
  forges: [],
  shared: false,
  checks: [],
  ...over,
});
const forgejo: Brick = { namespace: "catalog-public", name: "forgejo", title: "Forgejo", owner: "weebo_moderator", sync: "Synced", health: "Healthy" };

const image = p("weebodevimage", "weebo", { checks: [{ name: "argocd", value: "todo", reason: "Degraded", message: "" }], facets: [{ source: "argocd", name: "image" }] });
const si = p("weebo-si", "weebo", { relations: [{ type: "dependsOn", kind: "component", name: "weebodevimage" }, { type: "dependsOn", kind: "resource", name: "forgejo" }] });
const app = p("app-mobile", "mobile", { namespace: "team-mobile", shared: true, relations: [{ type: "dependsOn", kind: "component", team: "weebo", name: "weebodevimage" }, { type: "consumesApi", kind: "api", team: "mobile", name: "app-api" }] });
const lonely = p("lonely", "weebo");
const all = [image, si, app, lonely];

test("nodes are the projects that touch something and what they touch; the others are counted, unresolved listed", () => {
  const g = graphOf(all, resolve(all, [forgejo]));
  expect(g.nodes.map((n) => [n.label, n.nature, n.state])).toEqual([
    ["weebodevimage", "project", "todo"],
    ["argocd", "source", "none"],
    ["weebo-si", "project", "none"],
    ["Forgejo", "brick", "ok"],
    ["mobile/app-mobile", "project", "none"],
  ]);
  expect(g.links).toHaveLength(4);
  expect(g.unresolved.map((e) => e.target)).toEqual([{ kind: "unresolved", written: "mobile/app-api" }]);
  expect(g.alone).toBe(1);
});

test("the team filter keeps the team's nodes and their direct neighbours", () => {
  const g = graphOf(all, resolve(all, [forgejo]), "mobile");
  expect(g.nodes.map((n) => n.label)).toEqual(["mobile/app-mobile", "weebodevimage"]);
  expect(g.alone).toBe(0);
});

test("a row asks for something when its target does or does not resolve", () => {
  const rows = rowsOf(resolve(all, [forgejo]));
  expect(rows.map((r) => [r.from.label, r.to?.label, rowAction(r)])).toEqual([
    ["weebodevimage", "argocd", false],
    ["weebo-si", "weebodevimage", true],
    ["weebo-si", "Forgejo", false],
    ["mobile/app-mobile", "weebodevimage", true],
    ["mobile/app-mobile", undefined, true],
  ]);
  expect(projectState(p("x", "weebo", { ready: false }))).toBe("refused");
});
