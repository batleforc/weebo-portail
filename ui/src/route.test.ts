import { expect, test } from "vitest";
import { parseRoute, projectHref } from "./route";

test("hash routes", () => {
  expect(parseRoute("")).toEqual({ page: "bricks" });
  expect(parseRoute("#/briques")).toEqual({ page: "bricks" });
  expect(parseRoute("#/projets")).toEqual({ page: "projects" });
  expect(parseRoute("#/projets/team-weebo/weebodevimage")).toEqual({
    page: "project",
    namespace: "team-weebo",
    name: "weebodevimage",
  });
  expect(projectHref("team-weebo", "x")).toBe("#/projets/team-weebo/x");
});

test("a path that is not a DNS name is no project", () => {
  for (const bad of ["#/projets/../x", "#/projets/Team/x", "#/projets/a/b/c", "#/projets/a/%2e"]) {
    expect(parseRoute(bad)).toEqual({ page: "projects" });
  }
});
