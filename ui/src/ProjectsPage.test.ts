import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { BrickPage, Me, Project, ProjectPage, ProjectSummary, TeamTodo } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchBricks: vi.fn<(page?: string) => Promise<Result<BrickPage>>>(),
  fetchProjects: vi.fn<() => Promise<Result<ProjectPage>>>(),
  fetchProject: vi.fn<(ns: string, name: string) => Promise<Result<Project>>>(),
  fetchTeamTodo: vi.fn<(team: string) => Promise<Result<TeamTodo>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: false, selfService: false };

function summary(name: string, over: Partial<ProjectSummary> = {}): ProjectSummary {
  return { namespace: "team-weebo", name, team: "weebo", ready: true, reason: "Ready", forges: ["forgejo"], shared: false, ...over };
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
};

beforeEach(() => {
  vi.resetAllMocks();
  api.fetchMe.mockResolvedValue({ ok: true, value: me });
});

async function at(hash: string): Promise<ReturnType<typeof mount>> {
  window.history.replaceState(null, "", `/${hash}`);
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
  const wrapper = await at("#/projets");
  expect(api.fetchBricks).not.toHaveBeenCalled();
  expect(wrapper.get("nav [aria-current='page']").text()).toBe("Projets");
  const rows = wrapper.findAll("tbody tr");
  expect(rows).toHaveLength(3);
  expect(rows[0]?.text()).toContain("dev-cli");
  expect(rows[0]?.text()).toContain("non confirmé : OwnerNotConfirmed");
  expect(rows[0]?.text()).toContain("Refusé");
  const shared = rows.find((r) => r.text().includes("app-mobile"));
  expect(shared?.text()).toContain("partagé avec vous");
  expect(rows[2]?.get("a").attributes("href")).toBe("#/projets/team-weebo/weebodevimage");
  expect(wrapper.text()).toContain("3 projets");
});

test("an empty projects page says why", async () => {
  api.fetchProjects.mockResolvedValue(page([]));
  const wrapper = await at("#/projets");
  expect(wrapper.text()).toContain("Aucun projet lisible pour vous");
});

test("a project card shows its locations, an unconfirmed one empty, and https links only", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("#/projets/team-weebo/weebodevimage");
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
  expect(document.title).toBe("weebodevimage — Code · Weebo-SI");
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
  let wrapper = await at("#/projets/team-weebo/weebodevimage");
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
  wrapper = await at("#/projets/team-weebo/weebodevimage");
  const shown = wrapper.findAll("table")[1];
  expect(shown?.text()).toContain("Fin de vie");
  expect(shown?.findAll("tbody tr")[0]?.text()).toContain("fin de vie depuis le 2026-11-12");
  expect(shown?.findAll("tbody tr")[2]?.text()).toContain("non suivi");
  expect(wrapper.get("a[href='https://endoflife.date']").attributes("rel")).toContain("noopener");
  wrapper.unmount();
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, technologies: [] } });
  wrapper = await at("#/projets/team-weebo/weebodevimage");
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
  let wrapper = await at("#/projets/team-weebo/weebodevimage");
  let rows = wrapper.findAll("tbody tr");
  expect(rows[1]?.text()).toContain("miroir · en retard sur github");
  expect(rows[0]?.text()).not.toContain("miroir");
  expect(wrapper.text()).toContain("un miroir est en retard");
  // The argocd check belongs to Déploiement, not to Code.
  expect(wrapper.text()).not.toContain("une Application Argo CD est dégradée");
  wrapper.unmount();
  api.fetchProject.mockResolvedValue({
    ok: true,
    value: { ...behind, locations: [github, mirror], checks: [{ name: "mirror", value: "ok", reason: "SameCommit", message: "every location is at the same commit" }] },
  });
  wrapper = await at("#/projets/team-weebo/weebodevimage");
  rows = wrapper.findAll("tbody tr");
  expect(rows[1]?.text()).toContain("miroir · à jour");
  expect(wrapper.text()).toContain("tous les emplacements sont au même commit");
});

test("a refused project's card shows its reason and message, nothing else", async () => {
  api.fetchProject.mockResolvedValue({
    ok: true,
    value: { ...card, ready: false, reason: "OwnerNotConfirmed", message: "catalog-info.yaml of forgejo:a/b names \"weebo\" as owner, not \"mobile\".", title: null, visibility: null, sharedWith: [], warnings: [], links: [], locations: [] },
  });
  const wrapper = await at("#/projets/team-mobile/stolen");
  const refusal = wrapper.get(".refusal");
  expect(refusal.text()).toContain("Déclaration refusée");
  expect(refusal.text()).toContain("OwnerNotConfirmed");
  expect(refusal.text()).toContain("names \"weebo\" as owner");
  expect(wrapper.find("table").exists()).toBe(false);
});

test("a project refused by the apiserver is a 404 panel", async () => {
  api.fetchProject.mockResolvedValue({ ok: false, failure: "notFound" });
  const wrapper = await at("#/projets/team-weebo/weebodevimage");
  expect(wrapper.get("[role='alert']").text()).toContain("Cette page n'existe pas, ou vous n'y avez pas accès.");
});

test("following the hash changes page without reloading", async () => {
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
  api.fetchProjects.mockResolvedValue(page([summary("weebodevimage")]));
  const wrapper = await at("#/briques");
  expect(api.fetchBricks).toHaveBeenCalled();
  window.location.hash = "#/projets";
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  expect(api.fetchProjects).toHaveBeenCalled();
  expect(wrapper.findAll("tbody tr")).toHaveLength(1);
});

test("a project card counts its checks and opens on Code; Déploiement lists its Applications", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("#/projets/team-weebo/weebodevimage");
  expect(wrapper.text()).toContain("2 à faire · 0 à surveiller · 0 bon");
  const tabs = wrapper.get("nav[aria-label='Onglets du projet']");
  expect(tabs.get("[aria-current='page']").text()).toBe("Code");
  expect(wrapper.get("a[href='#/teams/weebo/a-faire']").text()).toBe("Ce que la team weebo a à faire");

  window.location.hash = "#/projets/team-weebo/weebodevimage/deploiement";
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  await flushPromises();
  expect(wrapper.get("nav[aria-label='Onglets du projet'] [aria-current='page']").text()).toBe("Déploiement");
  const rows = wrapper.findAll("tbody tr");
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
  const wrapper = await at("#/teams/weebo/a-faire");
  expect(api.fetchTeamTodo).toHaveBeenCalledWith("weebo");
  expect(wrapper.text()).toContain("À faire — team weebo");
  expect(wrapper.text()).toContain("À faire");
  expect(wrapper.text()).toContain("che-user-batleforc-test is OutOfSync/Degraded");
  expect(wrapper.text()).toContain("ouvrir l'Application dans Argo CD");
  expect(wrapper.get("a[href='#/projets/team-weebo/weebodevimage/deploiement']").text()).toBe("Voir le déploiement de weebodevimage");
  expect(document.title).toBe("À faire — team weebo · Weebo-SI");
});

test("an empty « à faire » page says so; another team's is a 404 panel", async () => {
  api.fetchTeamTodo.mockResolvedValue({ ok: true, value: { ...todo, items: [] } });
  const wrapper = await at("#/teams/weebo/a-faire");
  expect(wrapper.text()).toContain("Rien à faire pour la team « weebo ».");
  api.fetchTeamTodo.mockResolvedValue({ ok: false, failure: "notFound" });
  const other = await at("#/teams/mobile/a-faire");
  expect(other.get("[role='alert']").text()).toContain("vous n'y avez pas accès");
});
