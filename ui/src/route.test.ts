import { expect, test } from "vitest";
import { deploymentsHref, egoHref, graphHref, hrefOf, parseRoute, signInHref, projectHref, todoHref, workspaceHref } from "./route";

test("hash routes", () => {
  expect(parseRoute("")).toEqual({ page: "home" });
  expect(parseRoute("/")).toEqual({ page: "home" });
  expect(parseRoute("/workspaces/weebo-si")).toEqual({ page: "workspace", name: "weebo-si" });
  expect(workspaceHref("weebo-si")).toBe("/workspaces/weebo-si");
  expect(parseRoute("/workspaces")).toEqual({ page: "workspaces" });
  expect(parseRoute("/ce-qui-bloque")).toEqual({ page: "home", at: "bloque" });
  expect(parseRoute("/briques")).toEqual({ page: "bricks" });
  expect(parseRoute("/me")).toEqual({ page: "me" });
  expect(parseRoute("/me/x")).toEqual({ page: "notFound" });
  expect(parseRoute("/projets")).toEqual({ page: "projects" });
  expect(parseRoute("/projets/team-weebo/weebodevimage")).toEqual({
    page: "project",
    namespace: "team-weebo",
    name: "weebodevimage",
    tab: "code",
  });
  expect(parseRoute("/projets/team-weebo/weebodevimage/deploiement")).toEqual({
    page: "project",
    namespace: "team-weebo",
    name: "weebodevimage",
    tab: "deploiement",
  });
  for (const tab of ["interfaces", "exploitation"] as const) {
    expect(parseRoute(`/projets/team-weebo/weebodevimage/${tab}`)).toEqual({
      page: "project",
      namespace: "team-weebo",
      name: "weebodevimage",
      tab,
    });
  }
  expect(parseRoute("/briques/catalog-public/angos/exploitation")).toEqual({
    page: "brick",
    namespace: "catalog-public",
    name: "angos",
    tab: "exploitation",
  });
  expect(parseRoute("/projets/team-weebo/x/interface")).toEqual({ page: "projects" });
  expect(parseRoute("/teams/weebo/a-faire")).toEqual({ page: "todo", team: "weebo" });
  expect(projectHref("team-weebo", "x")).toBe("/projets/team-weebo/x");
  expect(projectHref("team-weebo", "x", "deploiement")).toBe("/projets/team-weebo/x/deploiement");
  expect(todoHref("weebo")).toBe("/teams/weebo/a-faire");
});

test("a path that is not a DNS name is no project, nor a team", () => {
  for (const bad of ["/projets/../x", "/projets/Team/x", "/projets/a/b/c", "/projets/a/%2e", "/projets/a/b/code/x"]) {
    expect(parseRoute(bad)).toEqual({ page: "projects" });
  }
  // RFC 0015 §4.2: out of the grammar is « introuvable », never another page.
  for (const bad of ["/teams/Weebo/a-faire", "/teams/a.b/a-faire", "/teams/weebo", `/teams/${"a".repeat(59)}/a-faire`]) {
    expect(parseRoute(bad)).toEqual({ page: "notFound" });
  }
  for (const bad of ["/workspaces/../x", "/workspaces/Mine", "/workspaces/a/b", "/workspaces/"]) {
    expect(parseRoute(bad)).toEqual({ page: "notFound" });
  }
});

test("RFC 0015: the graph's views, grouping, group and centre are in the address, and round-trip", () => {
  expect(parseRoute("/graphe")).toEqual({ page: "graph", view: "graph", by: "team" });
  expect(parseRoute("/graphe?par=system&groupe=infra&vue=tableau")).toEqual({ page: "graph", view: "table", by: "system", group: "infra" });
  // RFC 0014's `team=` is a group of the overview by team.
  expect(parseRoute("/graphe?team=weebo")).toEqual({ page: "graph", view: "graph", by: "team", group: "weebo" });
  expect(parseRoute("/graphe?par=x&vue=x")).toEqual({ page: "graph", view: "graph", by: "team" });
  expect(parseRoute(graphHref("table", "system", "a b/c"))).toEqual({ page: "graph", view: "table", by: "system", group: "a b/c" });
  expect(graphHref()).toBe("/graphe");
  expect(parseRoute("/graphe/team-weebo/weebodevimage?profondeur=2")).toEqual({ page: "egoGraph", kind: "project", namespace: "team-weebo", name: "weebodevimage", depth: 2, view: "graph" });
  expect(parseRoute("/graphe/briques/catalog-public/argocd?profondeur=9&vue=tableau")).toEqual({ page: "egoGraph", kind: "brick", namespace: "catalog-public", name: "argocd", depth: 1, view: "table" });
  expect(parseRoute(egoHref("brick", "catalog-public", "argocd", 2, "table"))).toEqual({ page: "egoGraph", kind: "brick", namespace: "catalog-public", name: "argocd", depth: 2, view: "table" });
  // Out of the grammar: never a centred view.
  expect(parseRoute("/graphe/Team_X/../y").page).not.toBe("egoGraph");
});

test("RFC 0015 decision 2: signing in names the page to come back to, the home page none", () => {
  expect(signInHref({ page: "project", namespace: "team-weebo", name: "weebodevimage", tab: "build" })).toBe("/auth/login?next=%2Fprojets%2Fteam-weebo%2Fweebodevimage%2Fbuild");
  expect(signInHref({ page: "graph", view: "table", by: "system" })).toBe("/auth/login?next=%2Fgraphe%3Fpar%3Dsystem%26vue%3Dtableau");
  expect(signInHref({ page: "home" })).toBe("/auth/login");
  expect(signInHref({ page: "notFound" })).toBe("/auth/login");
});

test("RFC 0017 phase 4: /deploiements, and nothing under it", () => {
  expect(parseRoute("/deploiements")).toEqual({ page: "deployments" });
  expect(parseRoute("/deploiements?team=weebo")).toEqual({ page: "deployments" });
  expect(hrefOf({ page: "deployments" })).toBe(deploymentsHref());
  expect(parseRoute(deploymentsHref())).toEqual({ page: "deployments" });
  expect(signInHref({ page: "deployments" })).toBe("/auth/login?next=%2Fdeploiements");
  for (const bad of ["/deploiements/x", "/deploiement", "/deploiements/"]) {
    expect(parseRoute(bad)).toEqual({ page: "notFound" });
  }
});
