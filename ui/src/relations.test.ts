import { expect, test } from "vitest";
import type { Brick, ProjectRelation, ProjectSummary, Workspace, WorkspaceList } from "./client";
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

const ws = (name: string, over: Partial<Workspace> = {}): Workspace => ({
  name,
  phase: "Running",
  state: "running",
  since: null,
  message: null,
  checks: [],
  diagnostics: [],
  open: { kind: "ide", url: "https://cde.example" },
  mirror: false,
  ...over,
});

test("RFC 0016: a workspace is hosted by the host brick, built on the project of its image, and uses the mirror only when mounted", () => {
  const che: Brick = { namespace: "catalog-public", name: "che", title: "Eclipse Che", owner: "platform" };
  const hub: Brick = { namespace: "catalog-public", name: "batlehub", title: "BatleHub", owner: "platform" };
  const image = p("weebodevimage", "weebo", { facets: [{ source: "angos", name: "weebo/weebodevimage" }] });
  const list: WorkspaceList = {
    namespace: "dev-ws-max",
    cheUrl: "https://cde.example",
    truncated: false,
    hostBrick: "che",
    mirrorBrick: "batlehub",
    items: [ws("weebo-si", { image: "registry.internal:5000/weebo/weebodevimage", mirror: true }), ws("bare", { image: "docker.io/library/rust" })],
  };
  const edges = resolve([image], [che, hub], list);
  const of = (name: string): [string, unknown][] => edges.filter((e) => "open" in e.from && e.from.name === name).map((e) => [e.type, e.target]);
  expect(of("weebo-si")).toEqual([
    ["hostedBy", { kind: "brick", brick: che }],
    ["image", { kind: "project", project: image }],
    ["mirror", { kind: "brick", brick: hub }],
  ]);
  // No mirror mounted: no mirror link; an image no project publishes is said as written.
  expect(of("bare")).toEqual([
    ["hostedBy", { kind: "brick", brick: che }],
    ["image", { kind: "unresolved", written: "docker.io/library/rust" }],
  ]);
  expect(usedBy(che, edges)).toHaveLength(2);
  // Nothing configured: no host nor mirror link; no list: no workspace at all.
  const fromWorkspaces = (l?: WorkspaceList): string[] => resolve([image], [che, hub], l).filter((e) => "open" in e.from).map((e) => e.type);
  expect(fromWorkspaces({ ...list, hostBrick: null, mirrorBrick: null })).toEqual(["image", "image"]);
  expect(fromWorkspaces()).toEqual([]);
});
