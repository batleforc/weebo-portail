import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { BrickPage, Me, Project, ProjectPage, ProjectSummary } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchBricks: vi.fn<(page?: string) => Promise<Result<BrickPage>>>(),
  fetchProjects: vi.fn<() => Promise<Result<ProjectPage>>>(),
  fetchProject: vi.fn<(ns: string, name: string) => Promise<Result<Project>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z" };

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
  expect(document.title).toBe("weebodevimage · Weebo-SI");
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
