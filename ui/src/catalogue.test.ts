// RFC 0013: what a row says, and the filter, sort and grouping of the
// catalogue, apart from any component.
import { expect, test } from "vitest";
import type { ProjectCheck, ProjectSummary } from "./client";
import { buildMark, codeMark, deployMark, groupsOf, matches, needsAction, teamsOf } from "./catalogue";

const check = (name: string, value: ProjectCheck["value"]): ProjectCheck => ({ name, value, reason: "", message: "" });
const p = (name: string, over: Partial<ProjectSummary> = {}): ProjectSummary => ({
  namespace: "team-weebo", name, team: "weebo", ready: true, forges: ["forgejo"], shared: false, checks: [], ...over,
});

test("a dimension is the worst of its checks; Build is never read from the project's checks", () => {
  const x = p("x", { checks: [check("mirror", "ok"), check("runtime-pinned", "watch"), check("argocd", "todo"), check("api-spec", "todo"), check("ci", "todo")] });
  expect(codeMark(x)).toBe("watch");
  // Interfaces' and Build's checks are no deployment.
  expect(deployMark(p("y", { checks: [check("api-spec", "todo"), check("ci", "todo")] }))).toBe("none");
  expect(deployMark(x)).toBe("todo");
  expect(buildMark(x)).toBe("none");
  expect(buildMark(p("b", { build: { statuses: 0, failed: 0, pending: 0 } }))).toBe("none");
  expect(buildMark(p("b", { build: { statuses: 2, failed: 0, pending: 1 } }))).toBe("watch");
  expect(buildMark(p("b", { build: { statuses: 2, failed: 1, pending: 1 } }))).toBe("todo");
  expect(buildMark(p("b", { build: { statuses: 2, failed: 0, pending: 0 } }))).toBe("ok");
  // Unknown is no health value: counted neither as good nor as an action.
  expect(codeMark(p("u", { checks: [check("mirror", "unknown")] }))).toBe("none");
});

test("needs action: not ready, or something to do or to watch", () => {
  expect(needsAction(p("ok", { checks: [check("argocd", "ok")] }))).toBe(false);
  expect(needsAction(p("refused", { ready: false }))).toBe(true);
  expect(needsAction(p("pending", { ready: null }))).toBe(true);
  expect(needsAction(p("build", { build: { statuses: 1, failed: 1, pending: 0 } }))).toBe(true);
});

test("the filter reads the row's text, as plain text", () => {
  const x = p("weebodevimage", { description: "Image (dev)", type: "service" });
  expect(matches(x, "  IMAGE ")).toBe(true);
  expect(matches(x, "forgejo")).toBe(true);
  expect(matches(x, "(dev)")).toBe(true);
  expect(matches(x, ".*")).toBe(false);
  expect(matches(x, "")).toBe(true);
});

test("groups by team, urgent first within a team, a project without team last", () => {
  const items = [
    p("b-quiet"),
    p("a-refused", { ready: false }),
    p("c-watch", { checks: [check("mirror", "watch")] }),
    p("m", { namespace: "team-mobile", team: "mobile" }),
    p("orphan", { namespace: "catalog-public", team: null }),
  ];
  const groups = groupsOf(items, { text: "", state: "all", sort: "state" });
  expect(groups.map((g) => [g.team, g.items.map((i) => i.name), g.action])).toEqual([
    ["mobile", ["m"], 0],
    ["weebo", ["a-refused", "c-watch", "b-quiet"], 2],
    [undefined, ["orphan"], 0],
  ]);
  expect(groupsOf(items, { text: "", state: "all", sort: "name", team: "weebo" })[0]?.items.map((i) => i.name)).toEqual(["a-refused", "b-quiet", "c-watch"]);
  expect(groupsOf(items, { text: "", state: "ok", sort: "state" }).flatMap((g) => g.items.map((i) => i.name))).toEqual(["m", "b-quiet", "orphan"]);
  expect(groupsOf(items, { text: "zzz", state: "all", sort: "state" })).toEqual([]);
});

test("the bay's teams: those whose namespace the viewer reads, not shares nor public copies", () => {
  const items = [
    p("a"),
    p("b"),
    p("shared", { namespace: "team-mobile", team: "mobile", shared: true }),
    p("public", { namespace: "catalog-public", team: "infra" }),
  ];
  expect(teamsOf(items)).toEqual([{ team: "weebo", count: 2 }]);
});
