import { expect, test } from "vitest";
import { parseRoute, projectHref, todoHref } from "./route";

test("hash routes", () => {
  expect(parseRoute("")).toEqual({ page: "bricks" });
  expect(parseRoute("#/briques")).toEqual({ page: "bricks" });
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
});
