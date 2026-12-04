// RFC 0017 phase 4 (§4.2, §4.5, §14): the Déploiements page. One row per
// Application, a brick and a facet of the same name being one; the brick's
// state from its project's facet, or « à jour » when every left-out one is;
// the team filter, « en retard seulement », the default order, the counts
// announced; and T8: only what the lists passed in hold.
import { mount } from "@vue/test-utils";
import { afterEach, expect, test, vi } from "vitest";
import type { Brick, ProjectSummary } from "./client";
import DeploymentsPage from "./components/DeploymentsPage.vue";
import { formatDate } from "./messages";
import { countRows, deploymentRows, filterRows, sortRows } from "./deployments";

const SI = "git.batleforc.fr/batleforc/weebo-si";

function project(name: string, team: string, more: Partial<ProjectSummary> = {}): ProjectSummary {
  return { namespace: `team-${team}`, name, title: name, team, ready: true, forges: [], shared: false, checks: [], ...more };
}

function brick(name: string, more: Partial<Brick> = {}): Brick {
  return {
    namespace: "catalog-public",
    name,
    title: name,
    owner: "platform",
    sync: "Synced",
    health: "Healthy",
    revision: "3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5",
    deployedAt: "2026-12-02T23:10:04Z",
    deployedFrom: SI,
    ...more,
  };
}

const si = project("weebo-si", "weebo", {
  repoKeys: [SI],
  deploy: [
    { name: "forgejo", state: "behind", version: "3f2a9c1", deployedAt: "2026-12-02T23:10:04Z" },
    { name: "argocd", state: "upToDate", version: "aaaaaaa", deployedAt: "2026-12-03T10:00:00Z" },
  ],
  facetsOmitted: { total: 2, upToDate: 2 },
});
const portail = project("weebo-portail", "weebo", {
  deploy: [
    { name: "weebo-portail", state: "behind", version: "v0.6.0", deployedAt: "2026-11-30T19:40:00Z" },
    { name: "weebo-portail-dev", state: "upToDate", version: "a1b2c3d", deployedAt: "2026-12-03T10:58:00Z" },
  ],
});
const hub = project("batlehub", "batlehub", {
  deploy: [
    { name: "weebo-batlehub", state: "notComparable", version: null, deployedAt: "2026-11-01T00:00:00Z" },
    { name: "batlehub-worker", state: "unknown", version: "v1.0.0", deployedAt: "2026-11-02T00:00:00Z" },
  ],
});
const bricks = [brick("forgejo"), brick("argocd"), brick("traefik"), brick("weebo-batlehub", { deployedFrom: null })];

test("a brick and a facet of the same name are one row, the brick's, with the facet's state", () => {
  const rows = deploymentRows([si, portail, hub], bricks);
  expect(rows.map((r) => r.name).sort()).toEqual(["argocd", "batlehub-worker", "forgejo", "traefik", "weebo-batlehub", "weebo-portail", "weebo-portail-dev"]);
  const forgejo = rows.find((r) => r.name === "forgejo");
  expect(forgejo).toMatchObject({ kind: "brick", owner: "forgejo", team: undefined, state: "behind", version: "3f2a9c1" });
  // Path 2: no `deployedFrom`, the facet of another listed project still gives its state.
  expect(rows.find((r) => r.name === "weebo-batlehub")).toMatchObject({ kind: "brick", state: "notComparable" });
  expect(rows.find((r) => r.name === "weebo-portail")).toMatchObject({ kind: "project", owner: "weebo-portail", team: "weebo", version: "v0.6.0" });
});

test("a brick left out of the 32: « à jour » when every left-out one is, else « non comparé »", () => {
  expect(deploymentRows([si], [brick("traefik")])[0]?.state).toBe("upToDate");
  const some = { ...si, facetsOmitted: { total: 2, upToDate: 1 } };
  expect(deploymentRows([some], [brick("traefik")])[0]?.state).toBe("notCompared");
  // Its project not listed: nothing to compare against.
  expect(deploymentRows([], [brick("traefik")])[0]).toMatchObject({ state: "notCompared", version: "3f2a9c1" });
});

test("the team filter (« plateforme » for the bricks) and « en retard seulement »", () => {
  const rows = deploymentRows([si, portail, hub], bricks);
  expect(filterRows(rows, { kind: "platform" }, false).every((r) => r.kind === "brick")).toBe(true);
  expect(filterRows(rows, { kind: "team", team: "batlehub" }, false).map((r) => r.name)).toEqual(["batlehub-worker"]);
  expect(filterRows(rows, { kind: "all" }, true).map((r) => r.name).sort()).toEqual(["forgejo", "weebo-portail"]);
  expect(countRows(rows)).toEqual({ behind: 2, notComparable: 1, total: 7 });
});

test("default order: en retard, état inconnu, non comparable, then the oldest deployment", () => {
  const rows = deploymentRows([si, portail, hub], bricks);
  expect(sortRows(rows, "state", "ascending", "plateforme").map((r) => r.name)).toEqual([
    "weebo-portail", // behind, 30/11
    "forgejo", // behind, 02/12
    "batlehub-worker",
    "weebo-batlehub",
    "argocd", // 02/12 23:10, then by name
    "traefik",
    "weebo-portail-dev",
  ]);
  expect(sortRows(rows, "team", "ascending", "plateforme").map((r) => r.team ?? "plateforme").slice(0, 2)).toEqual(["batlehub", "plateforme"]);
  expect(sortRows(rows, "deployedAt", "descending", "plateforme")[0]?.name).toBe("weebo-portail-dev");
});

test("descending flips the key only: never deployed last, versions by number", () => {
  const p = project("p", "x", {
    deploy: [
      { name: "never", state: "upToDate", version: "v0.9.0" },
      { name: "new", state: "upToDate", version: "v0.10.0", deployedAt: "2026-12-03T00:00:00Z" },
      { name: "old", state: "upToDate", version: "v0.2.0", deployedAt: "2026-11-01T00:00:00Z" },
    ],
  });
  const rows = deploymentRows([p], []);
  const names = (key: "deployedAt" | "version", dir: "ascending" | "descending"): string[] => sortRows(rows, key, dir, "plateforme").map((r) => r.name);
  expect(names("deployedAt", "ascending")).toEqual(["old", "new", "never"]);
  expect(names("deployedAt", "descending")).toEqual(["new", "old", "never"]);
  expect(names("version", "ascending")).toEqual(["old", "never", "new"]);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

function page(projects: ProjectSummary[], bs: Brick[] = bricks) {
  return mount(DeploymentsPage, { props: { projects, bricks: bs, bricksUnread: false, bricksTruncated: false, truncated: false } });
}

test("the table: one row per Application, state in words, links to the sheets, sortable headers", async () => {
  const wrapper = page([si, portail, hub]);
  const rows = wrapper.findAll("tbody tr");
  expect(rows.map((r) => r.get("th").text())[0]).toBe("weebo-portail");
  expect(rows[0]?.text()).toContain("en retard");
  expect(rows[0]?.get("a").attributes("href")).toBe("/projets/team-weebo/weebo-portail/deploiement");
  const forgejo = rows.find((r) => r.get("th").text() === "forgejo");
  expect(forgejo?.get("a").text()).toBe("forgejo · brique");
  expect(forgejo?.get("a").attributes("href")).toBe("/briques/catalog-public/forgejo");
  expect(forgejo?.text()).toContain("plateforme");
  expect(forgejo?.text()).toContain(formatDate("2026-12-02T23:10:04Z"));
  expect(wrapper.text()).toContain("non comparable");
  expect(wrapper.text()).toContain("état inconnu");
  const heads = wrapper.findAll("thead th");
  expect(heads.every((h) => h.attributes("scope") === "col")).toBe(true);
  expect(heads.map((h) => h.attributes("aria-sort"))).toEqual([undefined, undefined, undefined, undefined, "ascending", undefined]);
  await heads[0]?.get("button").trigger("click");
  expect(wrapper.findAll("thead th")[0]?.attributes("aria-sort")).toBe("ascending");
  expect(wrapper.findAll("tbody th")[0]?.text()).toBe("argocd");
  await wrapper.findAll("thead th")[0]?.get("button").trigger("click");
  expect(wrapper.findAll("thead th")[0]?.attributes("aria-sort")).toBe("descending");
  expect(wrapper.findAll("tbody th")[0]?.text()).toBe("weebo-portail-dev");
});

test("the counts are a permanent status region that follows the filters", async () => {
  const wrapper = page([si, portail, hub]);
  const status = (): string => wrapper.get("[role='status']").text();
  expect(status()).toBe("2 en retard · 1 non comparable · 7 Applications");
  await wrapper.get("label.team select").setValue("team:batlehub");
  expect(status()).toBe("0 en retard · 0 non comparable · 1 Application");
  await wrapper.get("label.team select").setValue("platform");
  expect(status()).toBe("1 en retard · 1 non comparable · 4 Applications");
  await wrapper.get("input[type='checkbox']").setValue(true);
  expect(status()).toBe("1 en retard · 1 non comparable · 4 Applications · 1 affichée");
  expect(wrapper.findAll("tbody th").map((t) => t.text())).toEqual(["forgejo"]);
  await wrapper.get("label.team select").setValue("team:batlehub");
  expect(wrapper.find("table").exists()).toBe(false);
  expect(wrapper.text()).toContain("Aucune Application ne correspond à ce filtre.");
  expect(wrapper.find("[role='status']").exists()).toBe(true);
});

test("nothing listed: the empty panel, the region still there", () => {
  const wrapper = page([], []);
  expect(wrapper.text()).toContain("Aucune Application Argo CD");
  expect(wrapper.get("[role='status']").text()).toBe("0 en retard · 0 non comparable · 0 Application");
});

test("what the page cannot list is said: past a project's 32, past 5 pages of bricks, bricks unread", async () => {
  const wrapper = page([si, portail, hub]);
  expect(wrapper.text()).toContain("2 Applications au-delà des 32 d'un projet");
  await wrapper.get("label.team select").setValue("team:batlehub");
  expect(wrapper.text()).not.toContain("au-delà des 32");
  expect(wrapper.text()).not.toContain("Liste des briques tronquée");
  await wrapper.setProps({ bricksTruncated: true });
  expect(wrapper.text()).toContain("Liste des briques tronquée");
  const unread = mount(DeploymentsPage, { props: { projects: [], bricks: [], bricksUnread: true, bricksTruncated: false, truncated: false } });
  expect(unread.text()).toContain("Aucune Application Argo CD dans les projets que vous listez.");
});

test("deployments_page_uses_listed_objects_only", () => {
  // T8: the page reads nothing; rows come from the lists passed in only.
  const fetch = vi.fn();
  vi.stubGlobal("fetch", fetch);
  vi.stubGlobal("XMLHttpRequest", vi.fn());
  const wrapper = page([portail], [brick("forgejo")]);
  expect(fetch).not.toHaveBeenCalled();
  expect(XMLHttpRequest).not.toHaveBeenCalled();
  // weebo-si is not listed: its facets never appear, nor its name, though forgejo says it deploys it.
  const names = wrapper.findAll("tbody th").map((t) => t.text());
  expect(names.sort()).toEqual(["forgejo", "weebo-portail", "weebo-portail-dev"]);
  expect(wrapper.text()).not.toContain("weebo-si");
  expect(wrapper.text()).not.toContain("argocd");
  expect(wrapper.findAll("tbody tr").find((r) => r.get("th").text() === "forgejo")?.text()).toContain("non comparé");
});
