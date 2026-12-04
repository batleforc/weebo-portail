// RFC 0008 phase 3 in the page: the Build tab of a project and of a brick,
// shown only when the API returned it (absent, not greyed, §4.5), with a
// padlock in words; RFC 0009 blocks 2 and 3 of the home page.
// T7: a status's name is text, a non-https link is no link.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { BrickDetail, BrickPage, HomeBlocks, Me, Project, ProjectBuild, ProjectPage, WorkspaceList } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchProject: vi.fn<(ns: string, name: string) => Promise<Result<Project>>>(),
  fetchBrick: vi.fn<(ns: string, name: string) => Promise<Result<BrickDetail>>>(),
  fetchWorkspaces: vi.fn<() => Promise<Result<WorkspaceList>>>(),
  fetchHome: vi.fn<() => Promise<Result<HomeBlocks>>>(),
  fetchProjects: vi.fn<() => Promise<Result<ProjectPage>>>(),
  fetchBricks: vi.fn<() => Promise<Result<BrickPage>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: true, selfService: false, plugins: [] };
const RUN = "https://git.weebo.poc/batleforc-org/WeeboDevImage/actions/runs/42";

const build: ProjectBuild = {
  branch: "main",
  commit: "a1b2c3d4e5f6",
  statuses: [
    { name: "build", state: "failure", lint: false, date: "2026-11-29T19:58:00Z", link: RUN },
    { name: "clippy", state: "success", lint: true, date: null, link: null },
    { name: "<script>alert(1)</script>", state: "pending", lint: false, date: null, link: "javascript:alert(1)" },
  ],
  checks: [{ name: "ci", value: "todo", reason: "Failing", message: "failing on main (a1b2c3d): build" }],
  permissionMissing: false,
};

const card: Project = {
  namespace: "team-weebo",
  name: "weebodevimage",
  team: "weebo",
  ready: true,
  reason: "Ready",
  message: "confirmed",
  visibility: "public",
  sharedWith: [],
  warnings: [],
  title: "weebodevimage",
  tags: [],
  links: [],
  locations: [],
  deployments: [],
  checks: [{ name: "mirror", value: "ok", reason: "SameCommit", message: "" }],
  technologies: [],
  eolShown: false,
  build,
  interfaces: [],
  exposedHosts: [],
  panels: [],
};

beforeEach(() => {
  vi.resetAllMocks();
  api.fetchMe.mockResolvedValue({ ok: true, value: me });
});

async function at(hash: string): Promise<ReturnType<typeof mount>> {
  window.history.replaceState(null, "", hash.startsWith("/") ? hash : `/${hash}`);
  const wrapper = mount(App);
  await flushPromises();
  return wrapper;
}

test("the Build tab lists the statuses, its link goes to the forge, and its checks count", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("/projets/team-weebo/weebodevimage/build");
  const build = wrapper.findAll(".band li")[1];
  expect(build?.get(".dim").text()).toBe("Build (accès restreint)");
  expect(build?.text()).toContain("À faire");
  expect(wrapper.text()).toContain("1 à faire · 0 à surveiller · 1 bon");
  expect(wrapper.text()).toContain("main · a1b2c3d");
  expect(wrapper.get(`a[href='${RUN}']`).attributes("target")).toBe("_blank");
  expect(wrapper.text()).toContain("(lint)");
  expect(wrapper.text()).toContain("un statut de CI est en échec sur la branche principale");
  // T7: text stays text; a javascript: link is no link.
  expect(wrapper.find("tbody script").exists()).toBe(false);
  expect(wrapper.text()).toContain("<script>alert(1)</script>");
  expect(wrapper.find("a[href^='javascript']").exists()).toBe(false);
});

test("without the right to read it, Build says « Réservé » and its checks are not counted", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, build: null } });
  const wrapper = await at("/projets/team-weebo/weebodevimage");
  expect(wrapper.findAll(".band li")[1]?.text()).toContain("Réservé");
  expect(wrapper.text()).toContain("0 à faire · 0 à surveiller · 1 bon");
  expect(wrapper.get("#sec-build").text()).toContain("n'est lisible que par l'équipe propriétaire");
  expect(wrapper.find(`a[href='${RUN}']`).exists()).toBe(false);
});

test("a refusal of the forge does not look like a project without CI", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, build: { ...build, statuses: [], checks: [], permissionMissing: true } } });
  const refused = await at("/projets/team-weebo/weebodevimage/build");
  expect(refused.text()).toContain("ForgePermissionMissing");
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, build: { ...build, statuses: [], checks: [] } } });
  const none = await at("/projets/team-weebo/weebodevimage/build");
  expect(none.text()).toContain("Aucun statut sur le dernier commit de la branche principale.");
});

const brick: BrickDetail = {
  namespace: "catalog-public",
  global: true,
  warnings: [],
  brick: { namespace: "catalog-public", name: "angos", title: "angos", owner: "weebo_moderator", sync: "Synced", health: "Healthy", link: null },
  build: null,
};

test("a brick's card: Déploiement, and Build for its owner only", async () => {
  api.fetchBrick.mockResolvedValue({ ok: true, value: brick });
  const other = await at("/briques/catalog-public/angos");
  expect(other.text()).toContain("weebo_moderator (brique globale)");
  expect(other.findAll(".band li").map((c) => c.text())).toEqual(["DéploiementÀ jour", "Build (accès restreint)Réservélisible par la team seulement", "Exploitation (accès restreint)Réservélisible par la team seulement"]);
  api.fetchBrick.mockResolvedValue({ ok: true, value: { ...brick, build } });
  const owner = await at("/briques/catalog-public/angos/build");
  expect(owner.findAll(".band li")[1]?.text()).toBe("Build (accès restreint)À faire");
  expect(owner.find(`a[href="${RUN}"]`).exists()).toBe(true);
});

test("the home page: the failing CI, then what to do on my projects, in the queue", async () => {
  api.fetchWorkspaces.mockResolvedValue({ ok: true, value: { namespace: "dev-ws-max", cheUrl: "https://cde.dev.weebo.poc", items: [], truncated: false } });
  api.fetchHome.mockResolvedValue({
    ok: true,
    value: {
      todo: [{ namespace: "team-weebo", name: "weebodevimage", title: null, checks: build.checks }],
      failing: [{ namespace: "team-weebo", name: "weebodevimage", status: "<b>build</b>", branch: "main", commit: "a1b2c3d4e5f6", link: RUN }],
      truncated: false,
      alerts: { items: [], silent: [], truncated: false },
    },
  });
  api.fetchProjects.mockResolvedValue({ ok: true, value: { items: [], truncated: false, catalog: { stale: false, updatedAt: null } } });
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
  const wrapper = await at("");
  expect(wrapper.findAll("main h2 .pixel").map((h) => h.text())).toEqual(["Mes projets", "Ce qui bloque", "Mes workspaces", "Briques de la plateforme"]);
  // The failing CI is listed once, as a CI row, not again as a `ci` check.
  expect(wrapper.findAll(".queue tbody tr").filter((r) => r.text().includes("projet · build"))).toHaveLength(1);
  expect(wrapper.text()).toContain("1 à faire · 0 à surveiller");
  expect(wrapper.find("a[href='/projets/team-weebo/weebodevimage/build']").exists()).toBe(true);
  expect(wrapper.text()).toContain("<b>build</b>");
  expect(wrapper.find("code b").exists()).toBe(false);
  expect(wrapper.text()).toContain("main · a1b2c3d");
  // Nothing to show: one line each; no Build source: no block 3.
  api.fetchHome.mockResolvedValue({ ok: true, value: { todo: [], failing: null, truncated: false, alerts: { items: [], silent: [], truncated: false } } });
  const empty = await at("");
  expect(empty.text()).toContain("Rien ne bloque.");
  expect(empty.text()).not.toContain("La CI est en échec");
});

test("RFC 0016: a brick's card says what it uses and who uses it, among the lists read, and leads to its graph", async () => {
  const valkey = { namespace: "catalog-public", name: "angos-valkey", title: "Valkey · angos", owner: "platform", sync: "Synced", health: "Healthy", link: null };
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [valkey], next: null, catalog: { stale: false, updatedAt: null } } });
  api.fetchProjects.mockResolvedValue({
    ok: true,
    value: {
      items: [{ namespace: "team-weebo", name: "weebo-base", team: "weebo", ready: true, forges: [], shared: false, checks: [], relations: [{ type: "dependsOn", kind: "resource", name: "angos" }] }],
      truncated: false,
      catalog: { stale: false, updatedAt: null },
    },
  });
  api.fetchBrick.mockResolvedValue({
    ok: true,
    value: {
      ...brick,
      warnings: ['catalog.weebo.io/depends-on[1] "X!" is not a valid reference: dropped'],
      brick: { ...brick.brick, relations: [{ type: "dependsOn", kind: "resource", name: "angos-valkey" }] },
    },
  });
  const card = await at("/briques/catalog-public/angos");
  const related = card.get("[aria-labelledby='brick-related-title']");
  expect(related.text()).toContain("Utilise 1");
  expect(related.text()).toContain("Valkey · angos");
  expect(related.text()).toContain("Utilisé par 1");
  expect(related.text()).toContain("weebo/weebo-base");
  expect(related.findAll("a").map((a) => a.attributes("href"))).toEqual(["/graphe/briques/catalog-public/angos", "/briques/catalog-public/angos-valkey", "/projets/team-weebo/weebo-base"]);
  // The annotation's dropped reference is a warning of the card.
  expect(card.text()).toContain("is not a valid reference: dropped");
});
