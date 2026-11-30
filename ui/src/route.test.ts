import { expect, test } from "vitest";
import { graphHref, parseRoute, projectHref, todoHref, workspaceHref } from "./route";

test("hash routes", () => {
  expect(parseRoute("")).toEqual({ page: "home" });
  expect(parseRoute("#/")).toEqual({ page: "home" });
  expect(parseRoute("#/workspaces/weebo-si")).toEqual({ page: "workspace", name: "weebo-si" });
  expect(workspaceHref("weebo-si")).toBe("#/workspaces/weebo-si");
  expect(parseRoute("#/workspaces")).toEqual({ page: "workspaces" });
  expect(parseRoute("#/ce-qui-bloque")).toEqual({ page: "home", at: "bloque" });
  expect(parseRoute("#/briques")).toEqual({ page: "bricks" });
  expect(parseRoute("#/me")).toEqual({ page: "me" });
  expect(parseRoute("#/me/x")).toEqual({ page: "bricks" });
  expect(parseRoute("#/projets")).toEqual({ page: "projects" });
  expect(parseRoute("#/projets/team-weebo/weebodevimage")).toEqual({
    page: "project",
    namespace: "team-weebo",
    name: "weebodevimage",
    tab: "code",
  });
  expect(parseRoute("#/projets/team-weebo/weebodevimage/deploiement")).toEqual({
    page: "project",
    namespace: "team-weebo",
    name: "weebodevimage",
    tab: "deploiement",
  });
  for (const tab of ["interfaces", "exploitation"] as const) {
    expect(parseRoute(`#/projets/team-weebo/weebodevimage/${tab}`)).toEqual({
      page: "project",
      namespace: "team-weebo",
      name: "weebodevimage",
      tab,
    });
  }
  expect(parseRoute("#/briques/catalog-public/angos/exploitation")).toEqual({
    page: "brick",
    namespace: "catalog-public",
    name: "angos",
    tab: "exploitation",
  });
  expect(parseRoute("#/projets/team-weebo/x/interface")).toEqual({ page: "projects" });
  expect(parseRoute("#/teams/weebo/a-faire")).toEqual({ page: "todo", team: "weebo" });
  expect(projectHref("team-weebo", "x")).toBe("#/projets/team-weebo/x");
  expect(projectHref("team-weebo", "x", "deploiement")).toBe("#/projets/team-weebo/x/deploiement");
  expect(todoHref("weebo")).toBe("#/teams/weebo/a-faire");
});

test("a path that is not a DNS name is no project, nor a team", () => {
  for (const bad of ["#/projets/../x", "#/projets/Team/x", "#/projets/a/b/c", "#/projets/a/%2e", "#/projets/a/b/code/x"]) {
    expect(parseRoute(bad)).toEqual({ page: "projects" });
  }
  for (const bad of ["#/teams/Weebo/a-faire", "#/teams/a.b/a-faire", "#/teams/weebo", `#/teams/${"a".repeat(59)}/a-faire`]) {
    expect(parseRoute(bad)).toEqual({ page: "bricks" });
  }
  for (const bad of ["#/workspaces/../x", "#/workspaces/Mine", "#/workspaces/a/b", "#/workspaces/"]) {
    expect(parseRoute(bad)).toEqual({ page: "bricks" });
  }
});

test("RFC 0014: the graph's view and team are in the address, and round-trip", () => {
  expect(parseRoute("#/graphe")).toEqual({ page: "graph", view: "graph" });
  expect(parseRoute("#/graphe?vue=tableau&team=weebo")).toEqual({ page: "graph", view: "table", team: "weebo" });
  expect(parseRoute("#/graphe?vue=x&team=Not_A_Team")).toEqual({ page: "graph", view: "graph" });
  expect(graphHref("table", "weebo")).toBe("#/graphe?vue=tableau&team=weebo");
  expect(parseRoute(graphHref("table", "weebo"))).toEqual({ page: "graph", view: "table", team: "weebo" });
  expect(graphHref()).toBe("#/graphe");
});
