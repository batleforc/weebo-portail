import { expect, test } from "vitest";
import type { Brick, ProjectSummary } from "./client";
import { MAX_SIDE, WORKSPACES_GROUP, ego, overview, projectState, rowAction, rowsOf, touchesCentre, touchesGroup } from "./graph";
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
const argocd: Brick = { namespace: "catalog-public", name: "argocd", title: "Argo CD", owner: "weebo_moderator", sync: "Synced", health: "Healthy" };
const forgejo: Brick = { namespace: "catalog-public", name: "forgejo", title: "Forgejo", owner: "weebo_moderator", sync: "Synced", health: "Healthy" };

const image = p("weebodevimage", "weebo", { system: "weebo-dev", checks: [{ name: "argocd", value: "todo", reason: "Degraded", message: "" }], facets: [{ source: "argocd", name: "image" }] });
const si = p("weebo-si", "weebo", { system: "infra", relations: [{ type: "dependsOn", kind: "component", name: "weebodevimage" }, { type: "dependsOn", kind: "resource", name: "forgejo" }] });
const app = p("app-mobile", "mobile", { namespace: "team-mobile", shared: true, relations: [{ type: "dependsOn", kind: "component", team: "weebo", name: "weebodevimage" }, { type: "consumesApi", kind: "api", team: "mobile", name: "app-api" }] });
const quiet = p("quiet", "ops");
const all = [image, si, app, quiet];
const edges = resolve(all, [argocd, forgejo]);

test("the overview is one node per team, every team, its relations counted and the internal ones on the node", () => {
  const o = overview(all, edges, "team");
  expect(o.nodes.map((n) => [n.label, n.nature, n.projects, n.internal, n.action])).toEqual([
    ["mobile", "group", 1, 0, 0],
    ["ops", "group", 1, 0, 0],
    ["weebo", "group", 2, 1, 1],
    ["Argo CD", "brick", 0, 0, 0],
    ["Forgejo", "brick", 0, 0, 0],
  ]);
  const name = (i: number): string => o.nodes[i]?.label ?? "";
  expect(o.links.map((l) => [name(l.from), name(l.to), l.count, l.declared])).toEqual([
    ["weebo", "Argo CD", 1, false],
    ["weebo", "Forgejo", 1, true],
    ["mobile", "weebo", 1, true],
  ]);
  expect(o.relations).toBe(5);
  expect(o.unresolved).toBe(1);
  // A group opens its table; a brick its centred view; a project never appears.
  expect(o.nodes[2]?.href).toBe("/graphe?groupe=weebo&vue=tableau");
  expect(o.nodes[3]?.href).toBe("/graphe/briques/catalog-public/argocd");
});

test("by system, projects without one form a named group, last", () => {
  const o = overview(all, edges, "system");
  expect(o.nodes.filter((n) => n.nature === "group").map((n) => [n.label, n.projects, n.href])).toEqual([
    ["infra", 1, "/graphe?par=system&groupe=infra&vue=tableau"],
    ["weebo-dev", 1, "/graphe?par=system&groupe=weebo-dev&vue=tableau"],
    ["", 2, undefined],
  ]);
  expect(rowsOf(edges, (e) => touchesGroup(e, "system", "infra")).map((r) => r.to?.label)).toEqual(["weebodevimage", "Forgejo"]);
});

test("the centred view: users on the left, uses on the right, neighbours recentre, the centre opens its card", () => {
  const v = ego({ kind: "project", project: image }, edges, 1);
  expect(v.centre.href).toBe("/projets/team-weebo/weebodevimage");
  expect(v.columns.map((c) => [c.side, c.level, c.nodes.map((n) => [n.label, n.href]), c.more])).toEqual([
    [
      "left",
      1,
      [
        ["mobile/app-mobile", "/graphe/team-mobile/app-mobile"],
        ["weebo-si", "/graphe/team-weebo/weebo-si"],
      ],
      0,
    ],
    ["right", 1, [["Argo CD", "/graphe/briques/catalog-public/argocd"]], 0],
  ]);
  expect(v.links).toHaveLength(3);
  // Depth 2: what its users use, beyond the centre.
  const two = ego({ kind: "project", project: image }, edges, 2);
  expect(two.columns.map((c) => [c.side, c.level, c.nodes.map((n) => n.label)])).toEqual([
    ["left", 2, []],
    ["left", 1, ["mobile/app-mobile", "weebo-si"]],
    ["right", 1, ["Argo CD"]],
    ["right", 2, []],
  ]);
  const unres = ego({ kind: "project", project: app }, edges, 1);
  expect(unres.unresolved.map((e) => e.target)).toEqual([{ kind: "unresolved", written: "mobile/app-api" }]);
});

test("ego_of_a_hub_is_bounded (T5): a brick used by 61 projects shows 24 and counts the rest", () => {
  const many = Array.from({ length: 61 }, (_, i) => p(`app-${String(i).padStart(2, "0")}`, "weebo", { facets: [{ source: "argocd", name: `a${String(i)}` }] }));
  const v = ego({ kind: "brick", brick: argocd }, resolve(many, [argocd]), 2);
  const left = v.columns.find((c) => c.side === "left" && c.level === 1);
  expect(left?.nodes).toHaveLength(MAX_SIDE);
  expect(left?.more).toBe(61 - MAX_SIDE);
  expect(left?.nodes[0]?.label).toBe("app-00");
  expect(v.links).toHaveLength(MAX_SIDE);
});

test("a cycle draws each node once, among the users", () => {
  const a = p("a", "weebo", { relations: [{ type: "dependsOn", kind: "component", name: "b" }] });
  const b = p("b", "weebo", { relations: [{ type: "dependsOn", kind: "component", name: "a" }] });
  const v = ego({ kind: "project", project: a }, resolve([a, b], []), 2);
  const labels = v.columns.flatMap((c) => c.nodes.map((n) => n.label));
  expect(labels).toEqual(["b"]);
});

test("a row asks for something when its target does or does not resolve", () => {
  const rows = rowsOf(edges);
  expect(rows.map((r) => [r.from.label, r.to?.label, rowAction(r)])).toEqual([
    ["weebodevimage", "Argo CD", false],
    ["weebo-si", "weebodevimage", true],
    ["weebo-si", "Forgejo", false],
    ["mobile/app-mobile", "weebodevimage", true],
    ["mobile/app-mobile", undefined, true],
  ]);
  expect(projectState(p("x", "weebo", { ready: false }))).toBe("refused");
});

test("RFC 0016: centred on a brick, the bricks it uses on the right, its users on the left; the overview draws a declaring brick as itself", () => {
  const dex: Brick = { ...forgejo, name: "dex", title: "Dex" };
  const che: Brick = { ...forgejo, name: "che", title: "Eclipse Che", relations: [{ type: "dependsOn", kind: "resource", name: "dex" }] };
  const user = p("weebo-che-project", "weebo", { relations: [{ type: "dependsOn", kind: "resource", name: "che" }] });
  const e = resolve([user], [dex, che]);
  const v = ego({ kind: "brick", brick: che }, e, 2);
  expect(v.columns.map((c) => [c.side, c.level, c.nodes.map((n) => [n.label, n.href])])).toEqual([
    ["left", 2, []],
    ["left", 1, [["weebo-che-project", "/graphe/team-weebo/weebo-che-project"]]],
    ["right", 1, [["Dex", "/graphe/briques/catalog-public/dex"]]],
    ["right", 2, []],
  ]);
  const o = overview([user], e, "team");
  const name = (i: number): string => o.nodes[i]?.label ?? "";
  expect(o.links.map((l) => [name(l.from), name(l.to), l.count])).toEqual([
    ["weebo", "Eclipse Che", 1],
    ["Eclipse Che", "Dex", 1],
  ]);
  expect(rowsOf(e, (x) => touchesCentre(x, { kind: "brick", brick: che })).map((r) => [r.from.label, r.to?.label])).toEqual([
    ["weebo-che-project", "Eclipse Che"],
    ["Eclipse Che", "Dex"],
  ]);
});

test("RFC 0016: Che's users include the viewer's workspaces; centred on a workspace, what it runs on; the overview groups them", () => {
  const che: Brick = { ...forgejo, name: "che", title: "Eclipse Che" };
  const hub: Brick = { ...forgejo, name: "batlehub", title: "BatleHub" };
  const img = p("weebodevimage", "weebo", { facets: [{ source: "angos", name: "weebo/weebodevimage" }] });
  const w = { name: "weebo-si", phase: "Running", state: "running" as const, since: null, message: null, checks: [], diagnostics: [], open: { kind: "ide" as const, url: "https://cde.example" }, image: "registry.weebo.poc/weebo/weebodevimage", mirror: true };
  const list = { namespace: "dev-ws-max", cheUrl: "https://cde.example", truncated: false, hostBrick: "che", mirrorBrick: "batlehub", items: [w] };
  const e = resolve([img], [che, hub], list);
  const onChe = ego({ kind: "brick", brick: che }, e, 1);
  expect(onChe.columns.find((c) => c.side === "left")?.nodes.map((n) => [n.label, n.nature, n.href])).toEqual([["weebo-si", "workspace", "/graphe/workspaces/weebo-si"]]);
  const onWs = ego({ kind: "workspace", workspace: w }, e, 1);
  expect(onWs.centre.href).toBe("/workspaces/weebo-si");
  expect(onWs.columns.find((c) => c.side === "right")?.nodes.map((n) => n.label)).toEqual(["weebodevimage", "BatleHub", "Eclipse Che"]);
  const o = overview([img], e, "team");
  const group = o.nodes.find((n) => n.key === WORKSPACES_GROUP);
  expect([group?.label, group?.projects, group?.href, group?.word]).toEqual(["Mes workspaces", 1, "/workspaces", "1 workspace · rien à traiter"]);
});
