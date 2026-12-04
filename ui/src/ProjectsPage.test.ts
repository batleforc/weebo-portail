import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { Brick, BrickPage, Me, WorkspaceList, Project, ProjectPage, ProjectSummary, TeamTodo } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchBricks: vi.fn<(page?: string) => Promise<Result<BrickPage>>>(),
  fetchBrickPages: vi.fn<() => Promise<Result<{ items: Brick[]; more: boolean }>>>(),
  fetchProjects: vi.fn<() => Promise<Result<ProjectPage>>>(),
  fetchProject: vi.fn<(ns: string, name: string) => Promise<Result<Project>>>(),
  fetchTeamTodo: vi.fn<(team: string) => Promise<Result<TeamTodo>>>(),
  fetchWorkspaces: vi.fn<() => Promise<Result<WorkspaceList>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: false, selfService: false, plugins: [] };

function summary(name: string, over: Partial<ProjectSummary> = {}): ProjectSummary {
  return { namespace: "team-weebo", name, team: "weebo", ready: true, reason: "Ready", forges: ["forgejo"], shared: false, checks: [], ...over };
}

function page(items: ProjectSummary[]): Result<ProjectPage> {
  return { ok: true, value: { items, truncated: false, catalog: { stale: false, updatedAt: "2026-11-29T21:58:00Z" } } };
}

const card: Project = {
  namespace: "team-weebo",
  name: "weebodevimage",
  team: "weebo",
  ready: true,
  reason: "Ready",
  message: "confirmed by forgejo:batleforc-org/WeeboDevImage",
  visibility: "team",
  sharedWith: ["mobile"],
  warnings: ["not confirmed, nothing read: forgejo:x/y"],
  title: "weebodevimage",
  type: "service",
  lifecycle: "production",
  tags: [],
  links: [{ url: "javascript:alert(1)", title: "evil" }],
  locations: [
    { forge: "forgejo", slug: "batleforc-org/WeeboDevImage", confirmed: true, visibility: "public", defaultBranch: "main", head: "a1b2c3d4e5f6", url: "https://git.weebo.poc/batleforc-org/WeeboDevImage" },
    { forge: "forgejo", slug: "x/y", confirmed: false },
  ],
  deployments: [
    { source: "argocd", name: "che-user-batleforc-test", sync: "OutOfSync", health: "Degraded", link: "https://argo.weebo.poc/applications/argocd/che-user-batleforc-test" },
    { source: "argocd", name: "evil", sync: "Synced", health: "Healthy", link: "javascript:alert(1)" },
    { source: "angos", name: "angos/weebodevimage", health: "Failed" },
  ],
  checks: [
    { name: "argocd", value: "todo", reason: "Degraded", message: "che-user-batleforc-test is OutOfSync/Degraded" },
    { name: "objects", value: "todo", reason: "Failed", message: "angos angos/weebodevimage is Failed" },
  ],
  technologies: [],
  eolShown: false,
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

test("the projects page lists one's team, shares in words, refused ones with their reason", async () => {
  api.fetchProjects.mockResolvedValue(
    page([
      summary("weebodevimage"),
      summary("app-mobile", { namespace: "team-mobile", team: "mobile", shared: true }),
      summary("dev-cli", { ready: false, reason: "OwnerNotConfirmed", forges: [] }),
    ]),
  );
  const wrapper = await at("/projets");
  // RFC 0013: three entries; projects and bricks are the catalogue's.
  expect(wrapper.get(".masthead nav [aria-current='page']").text()).toBe("Catalogue");
  const rows = wrapper.findAll("tbody tr:not(.grp)");
  expect(rows).toHaveLength(3);
  // Grouped by team; within a team the ones that ask for something first.
  expect(wrapper.findAll("tr.grp").map((g) => g.text())).toEqual(["Team mobile · 1 projet", "Team weebo · 2 projets · 1 à traiter"]);
  expect(rows[1]?.text()).toContain("dev-cli");
  expect(rows[1]?.text()).toContain("non confirmé : OwnerNotConfirmed");
  expect(rows[1]?.text()).toContain("Refusé");
  expect(rows[0]?.text()).toContain("app-mobile");
  expect(rows[0]?.text()).toContain("partagé avec vous");
  expect(rows[2]?.get("a").attributes("href")).toBe("/projets/team-weebo/weebodevimage");
  expect(wrapper.get("caption").text()).toBe("3 projets · regroupés par team · triés par état, les plus urgents d'abord");
});

test("RFC 0013: a row says Code, Build and Déploiement; the list filters, and says when nothing matches", async () => {
  api.fetchProjects.mockResolvedValue(
    page([
      summary("weebodevimage", {
        description: "Image de développement",
        type: "service",
        head: "3f9c2a1d5e6f7081",
        checks: [
          { name: "argocd", value: "todo" },
          { name: "runtime-pinned", value: "watch" },
        ],
        build: { statuses: 2, failed: 1, pending: 0 },
      }),
      summary("quiet", { checks: [{ name: "argocd", value: "ok" }], build: null }),
      summary("app-mobile", { namespace: "team-mobile", team: "mobile", shared: true }),
    ]),
  );
  const wrapper = await at("/projets");
  const row = wrapper.findAll("tbody tr:not(.grp)").find((r) => r.text().includes("weebodevimage"));
  expect(row?.text()).toContain("Image de développement · service");
  expect(row?.findAll("td.c-mark").map((c) => c.text())).toEqual(["À surveiller", "En échec", "À faire"]);
  expect(row?.text()).toContain("3f9c2a1");
  // Nothing judged, or a Build the viewer does not read: a dash with its words.
  const quiet = wrapper.findAll("tbody tr:not(.grp)").find((r) => r.text().includes("quiet"));
  expect(quiet?.findAll("td.c-mark .none [aria-hidden='true']").map((c) => c.text())).toEqual(["—", "—"]);
  expect(quiet?.get(".none .visually-hidden").text()).toBe("non jugé, ou non lisible pour vous");
  expect(quiet?.findAll("td.c-mark")[2]?.text()).toBe("Sain");

  await wrapper.get("input[type='search']").setValue("IMAGE");
  expect(wrapper.findAll("tbody tr:not(.grp)")).toHaveLength(1);
  expect(wrapper.get("caption").text()).toContain("1 sur 3 projets");
  // The count is said to a screen reader too, from a region always present.
  expect(wrapper.get(".bar + p[role='status']").text()).toContain("1 sur 3 projets");
  const [all, action, ok] = wrapper.findAll(".seg button");
  await wrapper.get("input[type='search']").setValue("");
  await ok?.trigger("click");
  expect(ok?.attributes("aria-pressed")).toBe("true");
  expect(wrapper.findAll("tbody tr:not(.grp)").map((r) => r.get("a").text())).toEqual(["app-mobile", "quiet"]);
  await action?.trigger("click");
  expect(wrapper.findAll("tbody tr:not(.grp)").map((r) => r.get("a").text())).toEqual(["weebodevimage"]);
  await all?.trigger("click");

  await wrapper.get("input[type='search']").setValue("xyz");
  expect(wrapper.find("table").exists()).toBe(false);
  expect(wrapper.get(".panel").text()).toContain("Aucun projet ne correspond à ce filtre.");
  await wrapper.get(".panel button").trigger("click");
  expect(wrapper.findAll("tbody tr:not(.grp)")).toHaveLength(3);
});

test("RFC 0013: the bay counts each collection, lists the viewer's teams, and a team narrows the list without a new read", async () => {
  api.fetchProjects.mockResolvedValue(page([summary("weebodevimage"), summary("dev-cli"), summary("app-mobile", { namespace: "team-mobile", team: "mobile", shared: true })]));
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
  const wrapper = await at("/projets");
  const bay = wrapper.get("nav[aria-label='Mes collections']");
  expect(bay.findAll("a").map((a) => a.text())).toEqual(["Graphe", "Déploiements", "Projets3 3", "Briques0 0", "Projets · Team weebo2 2", "À faire de la team · Team weebo"]);
  expect(bay.findAll("p.grp").map((h) => h.text())).toEqual(["Vue", "Catalogue", "Team weebo"]);
  expect(bay.find("h2").exists()).toBe(false);
  expect(bay.get("[aria-current='page']").attributes("href")).toBe("/projets");
  expect(api.fetchProjects).toHaveBeenCalledTimes(1);

  window.location.hash = "/projets?team=weebo";
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  expect(api.fetchProjects).toHaveBeenCalledTimes(1);
  expect(wrapper.findAll("tbody tr:not(.grp)")).toHaveLength(2);
  expect(wrapper.get("caption").text()).toContain("2 projets");
  expect(bay.get("[aria-current='page']").attributes("href")).toBe("/projets?team=weebo");
});

test("RFC 0013: a collection that cannot be read has no count, never a zero", async () => {
  api.fetchProjects.mockResolvedValue(page([summary("weebodevimage")]));
  api.fetchBricks.mockResolvedValue({ ok: false, failure: "unavailable" });
  const wrapper = await at("/projets");
  expect(wrapper.get("nav[aria-label='Mes collections']").text()).toContain("Briques— nombre inconnu");
});

test("RFC 0013 T3: a hostile description is text in the row, never markup", async () => {
  const evil = '<img src=x onerror="alert(1)"><script>alert(2)</script>';
  api.fetchProjects.mockResolvedValue(page([summary("weebodevimage", { description: evil })]));
  const wrapper = await at("/projets");
  const row = wrapper.get("tbody tr:not(.grp)");
  expect(row.text()).toContain(evil);
  expect(row.find("img").exists()).toBe(false);
  expect(row.find("script").exists()).toBe(false);
});

test("an empty projects page says why", async () => {
  api.fetchProjects.mockResolvedValue(page([]));
  const wrapper = await at("/projets");
  expect(wrapper.text()).toContain("Aucun projet lisible pour vous");
});

test("a project card shows its locations, an unconfirmed one empty, and https links only", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("/projets/team-weebo/weebodevimage");
  expect(api.fetchProject).toHaveBeenCalledWith("team-weebo", "weebodevimage");
  expect(wrapper.text()).toContain("Component · service · production");
  expect(wrapper.text()).toContain("mobile");
  const rows = wrapper.findAll("tbody tr");
  expect(rows[0]?.text()).toContain("a1b2c3d");
  expect(rows[0]?.get("a").attributes("href")).toBe("https://git.weebo.poc/batleforc-org/WeeboDevImage");
  expect(rows[1]?.text()).toContain("non confirmé : rien n'en est lu");
  expect(wrapper.text()).toContain("not confirmed, nothing read");
  // T9: the javascript: link is no link.
  expect(wrapper.find("a[href^='javascript']").exists()).toBe(false);
  expect(document.title).toBe("weebodevimage · Weebo-SI");
});

test("RFC 0008 §6.P.1/§6.P.2: the Code tab lists each technology with its source; end of life only when shown", async () => {
  const techs: Project = {
    ...card,
    technologies: [
      { name: "rust", version: "1.99.1", source: "mise.lock", product: "rust", support: "eol", eolFrom: "2026-11-12" },
      { name: "rust", version: "latest", source: "Containerfile", product: "rust" },
      { name: "jq", version: "1.8.2", source: "mise.lock" },
    ],
    checks: [{ name: "runtime-pinned", value: "watch", reason: "Unpinned", message: "rust latest (Containerfile)" }],
  };
  api.fetchProject.mockResolvedValue({ ok: true, value: techs });
  let wrapper = await at("/projets/team-weebo/weebodevimage");
  const table = wrapper.findAll("table")[1];
  const rows = table?.findAll("tbody tr") ?? [];
  expect(rows).toHaveLength(3);
  expect(rows[0]?.text()).toContain("1.99.1");
  expect(rows[0]?.text()).toContain("mise.lock");
  expect(rows[1]?.text()).toContain("non épinglé");
  // show_eol off: no column, no credit.
  expect(table?.text()).not.toContain("Fin de vie");
  expect(wrapper.text()).not.toContain("endoflife.date");
  expect(wrapper.text()).toContain("demandé en « latest »");
  wrapper.unmount();
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...techs, eolShown: true } });
  wrapper = await at("/projets/team-weebo/weebodevimage");
  const shown = wrapper.findAll("table")[1];
  expect(shown?.text()).toContain("Fin de vie");
  expect(shown?.findAll("tbody tr")[0]?.text()).toContain("fin de vie depuis le 2026-11-12");
  expect(shown?.findAll("tbody tr")[2]?.text()).toContain("non suivi");
  expect(wrapper.get("a[href='https://endoflife.date']").attributes("rel")).toContain("noopener");
  wrapper.unmount();
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, technologies: [] } });
  wrapper = await at("/projets/team-weebo/weebodevimage");
  expect(wrapper.text()).toContain("Technologies inconnues");
});

test("§6.P.4: a mirror behind GitHub says so on the card, with the mirror check in Code", async () => {
  const github = { forge: "github", slug: "batleforc/WeeboDevImage", confirmed: true, visibility: "public", defaultBranch: "main", head: "f0e1d2c3b4a5", url: "https://github.com/batleforc/WeeboDevImage" };
  const mirror = { ...card.locations[0], confirmed: true, forge: "forgejo", slug: "batleforc-org/WeeboDevImage", mirrorOf: "github:batleforc/WeeboDevImage" };
  const behind: Project = {
    ...card,
    warnings: [],
    locations: [github, { ...mirror, behind: "github:batleforc/WeeboDevImage" }],
    checks: [
      ...card.checks,
      { name: "mirror", value: "watch", reason: "NotSameCommit", message: "forgejo:batleforc-org/WeeboDevImage is behind github:batleforc/WeeboDevImage" },
    ],
  };
  api.fetchProject.mockResolvedValue({ ok: true, value: behind });
  let wrapper = await at("/projets/team-weebo/weebodevimage");
  let rows = wrapper.findAll("tbody tr");
  expect(rows[1]?.text()).toContain("miroir · en retard sur github");
  expect(rows[0]?.text()).not.toContain("miroir");
  expect(wrapper.text()).toContain("un miroir est en retard");
  // The argocd check belongs to Déploiement, not to Code.
  expect(wrapper.get("#sec-code").text()).not.toContain("une Application Argo CD est dégradée");
  expect(wrapper.get("#sec-deploiement").text()).toContain("une Application Argo CD est dégradée");
  wrapper.unmount();
  api.fetchProject.mockResolvedValue({
    ok: true,
    value: { ...behind, locations: [github, mirror], checks: [{ name: "mirror", value: "ok", reason: "SameCommit", message: "every location is at the same commit" }] },
  });
  wrapper = await at("/projets/team-weebo/weebodevimage");
  rows = wrapper.findAll("tbody tr");
  expect(rows[1]?.text()).toContain("miroir · à jour");
  expect(wrapper.text()).toContain("tous les emplacements sont au même commit");
});

test("a refused project's card shows its reason and message, nothing else", async () => {
  api.fetchProject.mockResolvedValue({
    ok: true,
    value: { ...card, ready: false, reason: "OwnerNotConfirmed", message: "catalog-info.yaml of forgejo:a/b names \"weebo\" as owner, not \"mobile\".", title: null, visibility: null, sharedWith: [], warnings: [], links: [], locations: [] },
  });
  const wrapper = await at("/projets/team-mobile/stolen");
  const refusal = wrapper.get(".refusal");
  expect(refusal.text()).toContain("Déclaration refusée");
  expect(refusal.text()).toContain("OwnerNotConfirmed");
  expect(refusal.text()).toContain("names \"weebo\" as owner");
  expect(wrapper.find("table").exists()).toBe(false);
});

test("a project refused by the apiserver is a 404 panel", async () => {
  api.fetchProject.mockResolvedValue({ ok: false, failure: "notFound" });
  const wrapper = await at("/projets/team-weebo/weebodevimage");
  expect(wrapper.get("[role='alert']").text()).toContain("Cette page n'existe pas, ou vous n'y avez pas accès.");
});

test("following the hash changes page without reloading", async () => {
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
  api.fetchProjects.mockResolvedValue(page([summary("weebodevimage")]));
  const wrapper = await at("/briques");
  expect(api.fetchBricks).toHaveBeenCalled();
  window.location.hash = "/projets";
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  expect(api.fetchProjects).toHaveBeenCalled();
  expect(wrapper.findAll("tbody tr:not(.grp)")).toHaveLength(1);
});

test("RFC 0013 phase 3: a card's breadcrumb keeps its state, its band says each dimension, a cell leads to its section", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = mount(App, { attachTo: document.body });
  window.history.replaceState(null, "", "/projets/team-weebo/weebodevimage");
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  const crumbs = wrapper.get("nav[aria-label=\"Fil d'Ariane\"]");
  expect(crumbs.findAll("a").map((a) => [a.text(), a.attributes("href")])).toEqual([
    ["Catalogue", "/projets"],
    ["Team weebo", "/projets?team=weebo"],
    ["weebodevimage", "/projets/team-weebo/weebodevimage"],
  ]);
  expect(crumbs.text()).toContain("À faire");
  expect(crumbs.text()).toContain("2 à faire · 0 à surveiller · 0 bon");
  // Five cells, always; Build and Exploitation not read by this viewer say « Réservé ».
  const cells = wrapper.findAll(".band li");
  expect(cells.map((c) => c.get(".dim").text())).toEqual(["Code", "Build (accès restreint)", "Interfaces", "Déploiement", "Exploitation (accès restreint)"]);
  expect(cells[1]?.text()).toContain("Réservé");
  expect(cells[3]?.text()).toContain("À faire");
  expect(cells[3]?.text()).toContain("une Application Argo CD est dégradée");
  expect(cells[3]?.get("a").attributes("href")).toBe("/projets/team-weebo/weebodevimage/deploiement");
  // Every section is on the page; the address points at one, which takes the focus.
  window.location.hash = "/projets/team-weebo/weebodevimage/deploiement";
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  expect(document.activeElement?.id).toBe("sec-deploiement");
  // Back to the bare address: its first section, not the top of the page.
  window.location.hash = "/projets/team-weebo/weebodevimage";
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  expect(document.activeElement?.id).toBe("sec-code");
  // Objets liés: the team; no slot without data.
  const related = wrapper.get("aside");
  expect(related.get("a[href='/teams/weebo/a-faire']").text()).toBe("Ce que la team weebo a à faire");
  expect(related.text()).not.toContain("Workspaces");
  expect(related.text()).toContain("Liens");
  wrapper.unmount();
});

test("a project card counts its checks; Déploiement lists its Applications", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("/projets/team-weebo/weebodevimage/deploiement");
  expect(wrapper.text()).toContain("2 à faire · 0 à surveiller · 0 bon");
  const rows = wrapper.get("#sec-deploiement").findAll("tbody tr");
  expect(rows).toHaveLength(3);
  // RFC 0007 phase 4: an angos CR, named with its brick, no sync column.
  expect(rows[2]?.text()).toContain("angos/weebodevimage");
  expect(rows[2]?.text()).toContain("pas de Sync");
  expect(wrapper.text()).toContain("un objet du projet dans une brique est en échec (Failed)");
  expect(rows[0]?.get("a").attributes("href")).toBe("https://argo.weebo.poc/applications/argocd/che-user-batleforc-test");
  // T9: the javascript: link is no link.
  expect(rows[1]?.find("a").exists()).toBe(false);
  expect(wrapper.text()).toContain("une Application Argo CD est dégradée");
  expect(wrapper.text()).toContain("che-user-batleforc-test is OutOfSync/Degraded");
});

const todo: TeamTodo = {
  team: "weebo",
  truncated: false,
  catalog: { stale: false, updatedAt: "2026-11-29T21:58:00Z" },
  items: [
    {
      namespace: "team-weebo",
      name: "weebodevimage",
      title: "weebodevimage",
      checks: [{ name: "argocd", value: "todo", reason: "Degraded", message: "che-user-batleforc-test is OutOfSync/Degraded" }],
    },
  ],
};

test("the « à faire » page of weebo shows the degraded Application, with the way to fix it", async () => {
  api.fetchTeamTodo.mockResolvedValue({ ok: true, value: todo });
  const wrapper = await at("/teams/weebo/a-faire");
  expect(api.fetchTeamTodo).toHaveBeenCalledWith("weebo");
  expect(wrapper.text()).toContain("À faire — team weebo");
  expect(wrapper.text()).toContain("À faire");
  expect(wrapper.text()).toContain("che-user-batleforc-test is OutOfSync/Degraded");
  expect(wrapper.text()).toContain("ouvrir l'Application dans Argo CD");
  expect(wrapper.get("a[href='/projets/team-weebo/weebodevimage/deploiement']").text()).toBe("Voir le déploiement de weebodevimage");
  expect(document.title).toBe("À faire — team weebo · Weebo-SI");
});

test("an empty « à faire » page says so; another team's is a 404 panel", async () => {
  api.fetchTeamTodo.mockResolvedValue({ ok: true, value: { ...todo, items: [] } });
  const wrapper = await at("/teams/weebo/a-faire");
  expect(wrapper.text()).toContain("Rien à faire pour la team « weebo ».");
  api.fetchTeamTodo.mockResolvedValue({ ok: false, failure: "notFound" });
  const other = await at("/teams/mobile/a-faire");
  expect(other.get("[role='alert']").text()).toContain("vous n'y avez pas accès");
});

test("RFC 0014: the card says what it uses and who uses it, from the lists read; a hostile or unknown reference is text, with no request", async () => {
  const image = summary("weebodevimage", { descriptorName: "WeeboDevImage", relations: [{ type: "dependsOn", kind: "component", team: "weebo", name: "n-existe-pas" }, { type: "dependsOn", kind: "resource", name: "forgejo" }] });
  const app = summary("app-mobile", { namespace: "team-mobile", team: "mobile", title: "<img src=x onerror=alert(1)>", relations: [{ type: "consumesApi", kind: "api", team: "weebo", name: "image-api" }, { type: "dependsOn", kind: "component", team: "weebo", name: "weebodevimage" }] });
  api.fetchProjects.mockResolvedValue(page([image, app]));
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [{ namespace: "catalog-public", name: "forgejo", title: "Forgejo", owner: "weebo_moderator" }], next: null, catalog: { stale: false, updatedAt: null } } });
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("/projets/team-weebo/weebodevimage");
  const text = wrapper.find(".related").text();
  expect(text).toContain("Utilise 2");
  expect(text).toContain("weebo/n-existe-pas");
  expect(text).toContain("non résolue");
  expect(text).toContain("vérifiez le nom, ou demandez à l'autre team de partager le projet");
  expect(text).toContain("Forgejo");
  // T2: the declarer is named team/name, never by its free title.
  expect(text).toContain("Utilisé par 1");
  expect(text).toContain("mobile/app-mobile");
  expect(text).not.toContain("onerror");
  expect(wrapper.find(".related img").exists()).toBe(false);
  // T1: the unresolved line has no link, and resolving asked nothing more.
  const links = wrapper.findAll(".related .uses a").map((a) => a.attributes("href"));
  expect(links).toEqual(["/briques/catalog-public/forgejo", "/projets/team-mobile/app-mobile"]);
  expect(api.fetchProject.mock.calls.every(([, name]) => name === "weebodevimage")).toBe(true);
});

const forgejoBrick: Brick = { namespace: "catalog-public", name: "forgejo", title: "Forgejo", owner: "weebo_moderator", sync: "Synced", health: "Healthy" };
const evilName = "<img src=x onerror=alert(1)>";

function graphLists(): void {
  api.fetchProjects.mockResolvedValue(
    page([
      summary("weebodevimage", { checks: [{ name: "argocd", value: "todo" }] }),
      summary("weebo-si", { relations: [{ type: "dependsOn", kind: "component", name: "weebodevimage" }, { type: "dependsOn", kind: "resource", name: "forgejo" }] }),
      summary("app-mobile", { namespace: "team-mobile", team: "mobile", shared: true, relations: [{ type: "consumesApi", kind: "api", team: "mobile", name: "app-api" }, { type: "dependsOn", kind: "component", team: "weebo", name: "weebodevimage" }] }),
      summary("lonely", { title: evilName }),
    ]),
  );
  api.fetchBrickPages.mockResolvedValue({ ok: true, value: { items: [forgejoBrick], more: false } });
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
}

test("RFC 0015: the overview is one node per team, its relations counted, a group opening its table", async () => {
  graphLists();
  const wrapper = await at("/graphe");
  expect(wrapper.get("h1").text()).toBe("Graphe");
  expect(wrapper.get("nav[aria-label='Mes collections'] [aria-current='page']").attributes("href")).toBe("/graphe");
  expect(wrapper.findAll("main p[role='status']").some((x) => x.text().includes("2 groupes · 1 brique · 4 relations · 1 non résolue"))).toBe(true);
  const nodes = wrapper.findAll("svg[role='group'] a.n").map((a) => [a.attributes("aria-label"), a.attributes("href")]);
  expect(nodes).toEqual([
    ["mobile, groupe, 1 projet · rien à traiter, ouvrir le tableau", "/graphe?groupe=mobile&vue=tableau"],
    ["weebo, groupe, 3 projets · 1 interne · 1 à traiter, ouvrir le tableau", "/graphe?groupe=weebo&vue=tableau"],
    ["Forgejo, brique, brique · À jour, recentrer", "/graphe/briques/catalog-public/forgejo"],
  ]);
  expect(wrapper.findAll("svg text.count").map((x) => x.text())).toEqual(["1", "1"]);
  expect(wrapper.get("ul.unres").text()).toContain("mobile/app-mobile → mobile/app-api · consomme l'API app-api · non résolue");
});

test("RFC 0015: a group's table lists its relations only, with the way back", async () => {
  graphLists();
  const wrapper = await at("/graphe?groupe=mobile&vue=tableau");
  expect(wrapper.find("svg[role='group']").exists()).toBe(false);
  expect(wrapper.text()).toContain("Relations du groupe mobile");
  const rows = wrapper.findAll("tbody tr").map((r) => r.findAll("th, td").map((c) => c.text()));
  expect(rows).toEqual([
    ["mobile/app-mobile", "dépend de", "weebodevimage", "À faire"],
    ["mobile/app-mobile", "consomme l'API app-api", "mobile/app-api", "non résolue"],
  ]);
});

test("RFC 0015: centred on a project, its users left, its uses right; a neighbour recentres, the centre opens the card", async () => {
  graphLists();
  const wrapper = await at("/graphe/team-weebo/weebodevimage");
  expect(wrapper.get("h1").text()).toBe("Graphe · weebodevimage");
  expect(wrapper.findAll("main p[role='status']").some((x) => x.text().includes("weebodevimage · utilisé par 2 · utilise 0"))).toBe(true);
  const nodes = wrapper.findAll("svg[role='group'] a.n").map((a) => [a.attributes("aria-label"), a.attributes("href")]);
  expect(nodes).toEqual([
    ["mobile/app-mobile, projet, Non jugé, recentrer, utilisé par", "/graphe/team-mobile/app-mobile"],
    ["weebo-si, projet, Non jugé, recentrer, utilisé par", "/graphe/team-weebo/weebo-si"],
    ["weebodevimage, projet, À faire, ouvrir la fiche", "/projets/team-weebo/weebodevimage"],
  ]);
  expect(wrapper.get<HTMLSelectElement>("select").element.value).toBe("1");
  // The card leads here.
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const cardPage = await at("/projets/team-weebo/weebodevimage");
  expect(cardPage.get(".see-graph a").attributes("href")).toBe("/graphe/team-weebo/weebodevimage");
});

test("ego_of_an_unlisted_project_says_nothing_of_it (T3): absent and unreadable give the same page, and no request", async () => {
  graphLists();
  const absent = await at("/graphe/team-weebo/n-existe-pas");
  graphLists();
  const hidden = await at("/graphe/team-mobile/secret");
  expect(absent.get("main .panel").text()).toBe(hidden.get("main .panel").text());
  expect(absent.get("main .panel").text()).toContain("pas dans votre catalogue");
  expect(api.fetchProject).not.toHaveBeenCalled();
});

test("hostile_names_are_text_in_both_views (T7): a name is never markup, drawn or in a table", async () => {
  api.fetchProjects.mockResolvedValue(page([summary("a", { system: evilName, relations: [{ type: "dependsOn", kind: "component", team: "x", name: "img.src" }] }), summary("b", { team: evilName, namespace: "team-b", relations: [{ type: "dependsOn", kind: "component", team: "weebo", name: "a" }] })]));
  api.fetchBrickPages.mockResolvedValue({ ok: true, value: { items: [], more: false } });
  for (const hash of ["/graphe", "/graphe?par=system", "/graphe?vue=tableau", "/graphe/team-weebo/a", "/graphe/team-weebo/a?vue=tableau"]) {
    const wrapper = await at(hash);
    expect(wrapper.find("main img").exists()).toBe(false);
    expect(wrapper.findAll("[onerror]")).toHaveLength(0);
    // As text, or whole in a node's accessible name when the drawing shortens it.
    const named = wrapper.findAll("[aria-label]").some((x) => (x.attributes("aria-label") ?? "").includes(evilName));
    expect(wrapper.text().includes(evilName) || named, hash).toBe(true);
  }
});

test("RFC 0015: nothing to show says so; unreadable bricks are said", async () => {
  api.fetchProjects.mockResolvedValue(page([summary("lonely")]));
  api.fetchBrickPages.mockResolvedValue({ ok: false, failure: "unavailable" });
  let wrapper = await at("/graphe");
  expect(wrapper.text()).toContain("Aucune relation");
  expect(wrapper.text()).toContain("Briques illisibles");
  wrapper = await at("/graphe/team-weebo/lonely");
  expect(wrapper.text()).toContain("lonely n'utilise rien et n'est utilisé par aucun projet que vous lisez.");
});

test("workspace_edges_are_the_viewers_only (RFC 0016 T1): without the dashboard, no workspace is read nor drawn; with it, only the viewer's list, and another name is not found", async () => {
  graphLists();
  const off = await at("/graphe/briques/catalog-public/forgejo");
  expect(api.fetchWorkspaces).not.toHaveBeenCalled();
  expect(off.findAll("svg a.n.workspace")).toHaveLength(0);
  graphLists();
  api.fetchMe.mockResolvedValue({ ok: true, value: { ...me, dashboard: true } });
  api.fetchWorkspaces.mockResolvedValue({
    ok: true,
    value: {
      namespace: "dev-ws-max",
      cheUrl: "https://cde.example",
      truncated: false,
      hostBrick: "forgejo",
      items: [{ name: "mine", phase: "Running", state: "running", since: null, message: null, checks: [], diagnostics: [], open: { kind: "ide", url: "https://cde.example" }, mirror: false }],
    },
  });
  const on = await at("/graphe/briques/catalog-public/forgejo");
  expect(on.findAll("svg a.n.workspace").map((a) => a.attributes("aria-label"))).toEqual(["mine, workspace, En marche, recentrer, utilisé par"]);
  const theirs = await at("/graphe/workspaces/theirs");
  expect(theirs.get("main .panel").text()).toContain("Ce workspace n'est pas parmi les vôtres.");
});

test("RFC 0017 phase 4: /deploiements reads the Graphe page's lists, nothing else, and is in the bay", async () => {
  api.fetchProjects.mockResolvedValue(page([summary("weebo-portail", { deploy: [{ name: "weebo-portail", state: "behind", version: "v0.6.0", deployedAt: "2026-11-30T19:40:00Z" }] })]));
  api.fetchBrickPages.mockResolvedValue({ ok: true, value: { items: [forgejoBrick], more: false } });
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
  let wrapper = await at("/deploiements");
  expect(wrapper.get("h1").text()).toBe("Déploiements");
  expect(wrapper.get("nav[aria-label='Mes collections'] [aria-current='page']").attributes("href")).toBe("/deploiements");
  expect(wrapper.findAll("main tbody th").map((t) => t.text())).toEqual(["weebo-portail", "forgejo"]);
  expect(api.fetchProject).not.toHaveBeenCalled();
  expect(api.fetchTeamTodo).not.toHaveBeenCalled();
  wrapper.unmount();
  // Unreadable bricks never stop the page: the projects' Applications, and the reason.
  api.fetchBrickPages.mockResolvedValue({ ok: false, failure: "unavailable" });
  wrapper = await at("/deploiements");
  expect(wrapper.findAll("main tbody th").map((t) => t.text())).toEqual(["weebo-portail"]);
  expect(wrapper.text()).toContain("Briques illisibles");
  wrapper.unmount();
});

test("self-service has no bay: none of its entries is about offers", async () => {
  api.fetchMe.mockResolvedValue({ ok: true, value: { ...me, selfService: true } });
  const wrapper = await at("/self-service");
  expect(wrapper.find("nav[aria-label='Mes collections']").exists()).toBe(false);
});
