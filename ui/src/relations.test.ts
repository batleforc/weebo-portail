import { expect, test } from "vitest";
import type { Brick, ProjectRelation, ProjectSummary } from "./client";
import { resolve, usedBy, uses } from "./relations";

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
const dep = (name: string, team?: string): ProjectRelation => ({ type: "dependsOn", kind: "component", name, ...(team ? { team } : {}) });
const forgejo: Brick = { namespace: "catalog-public", name: "forgejo", title: "Forgejo", owner: "weebo_moderator" };

test("a reference resolves by object name or descriptor name, without case, in the declaring team by default", () => {
  const image = p("weebodevimage", "weebo");
  const cli = p("dev-cli", "weebo", { descriptorName: "DevCli" });
  const si = p("weebo-si", "weebo", { relations: [dep("WeeboDevImage"), dep("devcli"), { type: "dependsOn", kind: "resource", name: "Forgejo" }] });
  const edges = uses(si, resolve([image, cli, si], [forgejo]));
  expect(edges.map((e) => e.target)).toEqual([
    { kind: "project", project: image },
    { kind: "project", project: cli },
    { kind: "brick", brick: forgejo },
  ]);
});

test("an API leads to every project of its team that provides it, by providesApis or kind: API", () => {
  const portal = p("weebo-portail", "weebo", { apis: ["portal-api"] });
  const twin = p("portal-twin", "weebo", { relations: [{ type: "providesApi", kind: "api", name: "portal-api" }] });
  const app = p("app-mobile", "mobile", { relations: [{ type: "consumesApi", kind: "api", team: "weebo", name: "portal-api" }] });
  const edges = resolve([portal, twin, app], []);
  expect(uses(app, edges).map((e) => e.target)).toEqual([
    { kind: "project", project: portal },
    { kind: "project", project: twin },
  ]);
  // providesApis is not a use.
  expect(uses(twin, edges)).toEqual([]);
});

test("unresolved_makes_no_request: absent and unreadable are the same « non résolue », as written", () => {
  const app = p("app-mobile", "mobile", { relations: [dep("weebodevimage", "weebo"), dep("n-existe-pas", "weebo")] });
  const edges = resolve([app], []);
  expect(edges.map((e) => e.target)).toEqual([
    { kind: "unresolved", written: "weebo/weebodevimage" },
    { kind: "unresolved", written: "weebo/n-existe-pas" },
  ]);
});

test("used_by_names_the_declarer_by_team_and_name: only listed declarers, never itself", () => {
  const image = p("weebodevimage", "weebo", { relations: [dep("weebodevimage")] });
  const app = p("app-mobile", "mobile", { title: "Weebo officiel", relations: [dep("weebodevimage", "weebo")] });
  const edges = resolve([image, app], []);
  expect(usedBy(image, edges).map((e) => e.from)).toEqual([app]);
  expect(uses(image, edges)).toEqual([{ from: image, type: "dependsOn", target: { kind: "unresolved", written: "weebodevimage" } }]);
  // The same list without the declarer: nobody uses it.
  expect(usedBy(image, resolve([image], []))).toEqual([]);
});

test("facets are links the cluster knows: one per source, to the brick of that name or to the source itself", () => {
  const argocd: Brick = { namespace: "catalog-public", name: "argocd", title: "Argo CD", owner: "weebo_moderator" };
  const image = p("weebodevimage", "weebo", {
    facets: [
      { source: "argocd", name: "image" },
      { source: "argocd", name: "image-dev" },
      { source: "angos", name: "angos/weebodevimage" },
    ],
  });
  expect(uses(image, resolve([image], [argocd])).map((e) => [e.type, e.target])).toEqual([
    ["deployedBy", { kind: "brick", brick: argocd }],
    ["objectsIn", { kind: "source", name: "angos" }],
  ]);
});

test("RFC 0016: a brick declares what it uses, and is used by projects and bricks alike", () => {
  const dex: Brick = { namespace: "catalog-public", name: "dex", title: "Dex", owner: "platform" };
  const che: Brick = { namespace: "catalog-public", name: "che", title: "Eclipse Che", owner: "platform", relations: [{ type: "dependsOn", kind: "resource", name: "dex" }, { type: "dependsOn", kind: "resource", name: "absent" }, { type: "dependsOn", kind: "component", team: "weebo", name: "weebodevimage" }] };
  const image = p("weebodevimage", "weebo", { relations: [{ type: "dependsOn", kind: "resource", name: "che" }] });
  const edges = resolve([image], [dex, che]);
  expect(uses(che, edges).map((e) => e.target)).toEqual([
    { kind: "brick", brick: dex },
    { kind: "unresolved", written: "absent" },
    { kind: "project", project: image },
  ]);
  expect(usedBy(dex, edges).map((e) => e.from)).toEqual([che]);
  expect(usedBy(che, edges).map((e) => e.from)).toEqual([image]);
  // A brick's component reference without a team resolves to nothing: a brick has no team.
  const lost: Brick = { ...che, relations: [{ type: "dependsOn", kind: "component", name: "weebodevimage" }] };
  expect(uses(lost, resolve([image], [lost])).map((e) => e.target.kind)).toEqual(["unresolved"]);
});
