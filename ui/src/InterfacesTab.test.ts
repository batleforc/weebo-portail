// RFC 0008 phases 4 and 5 in the page: the Interfaces tab of a project
// (read with it), and the Exploitation tab of a project and of a brick,
// shown only when the API returned it, with a padlock in words.
// T4: a definition given as a URL is a link only if https; T5: no content.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { BrickDetail, Me, Project } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchProject: vi.fn<(ns: string, name: string) => Promise<Result<Project>>>(),
  fetchBrick: vi.fn<(ns: string, name: string) => Promise<Result<BrickDetail>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: false, selfService: false, plugins: [] };
const CLICKSTACK = "https://clickstack.weebo.poc/search?service=weebodevimage";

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
  checks: [
    { name: "api-spec", value: "unknown", reason: "SpecNotRead", message: "definition not read: metadata-service" },
    { name: "api-exposure", value: "ok", reason: "Exposed", message: "exposes image.weebo.poc" },
  ],
  technologies: [],
  eolShown: false,
  interfaces: [
    { name: "weebodevimage-api", type: "openapi", lifecycle: "production", owner: "weebo", path: "docs/openapi.yaml", spec: "readable" },
    { name: "metadata-service", type: "openapi", lifecycle: "experimental", owner: "weebo", link: "https://169.254.169.254/latest/meta-data", spec: "unknown" },
    { name: "evil", type: "openapi", lifecycle: "experimental", owner: "weebo", link: "javascript:alert(1)", spec: "unreadable" },
  ],
  exposedHosts: ["image.weebo.poc"],
  panels: [],
  operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], changes: [], changeConditions: [], dashboardUrl: CLICKSTACK, links: [{ title: "Supervision", url: CLICKSTACK }] },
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

test("the Interfaces tab: each interface, its definition's state in words, the exposed hosts, its checks", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("/projets/team-weebo/weebodevimage/interfaces");
  expect(wrapper.findAll(".band .dim").map((a) => a.text())).toEqual([
    "Code",
    "Build (accès restreint)",
    "Interfaces",
    "Déploiement",
    "Exploitation (accès restreint)",
  ]);
  expect(wrapper.text()).toContain("lue dans docs/openapi.yaml");
  expect(wrapper.text()).toContain("non lue");
  expect(wrapper.text()).toContain("illisible");
  expect(wrapper.text()).toContain("image.weebo.poc");
  expect(wrapper.text()).toContain("une spécification n'a pas été lue (lien, ou chemin hors du dépôt)");
  // « inconnu » apart from the good ones in the health line.
  expect(wrapper.text()).toContain("0 à faire · 0 à surveiller · 1 bon");
  // T4: the https link is a link, opened elsewhere; javascript: is none.
  expect(wrapper.get("a[href='https://169.254.169.254/latest/meta-data']").attributes("rel")).toContain("noopener");
  expect(wrapper.find("a[href^='javascript']").exists()).toBe(false);
  // Its checks are in its section, not in Déploiement.
  const deploy = wrapper.get("#sec-deploiement");
  expect(deploy.text()).not.toContain("api-spec");
  expect(deploy.text()).not.toContain("une spécification n'a pas été lue");
  expect(wrapper.get("#sec-interfaces").text()).toContain("une spécification n'a pas été lue");
});

test("nothing declared, nothing exposed: said in words", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, interfaces: [], exposedHosts: [], checks: [] } });
  const wrapper = await at("/projets/team-weebo/weebodevimage/interfaces");
  expect(wrapper.text()).toContain("Aucune interface déclarée.");
  expect(wrapper.text()).toContain("aucun hôte exposé");
});

test("the Exploitation tab: a link to ClickStack, absent without the right to read it", async () => {
  api.fetchProject.mockResolvedValue({ ok: true, value: card });
  const wrapper = await at("/projets/team-weebo/weebodevimage/exploitation");
  const link = wrapper.get(`a[href='${CLICKSTACK}']`);
  expect(link.attributes("target")).toBe("_blank");
  expect(link.attributes("aria-label")).toContain("weebodevimage");
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, operations: null } });
  const other = await at("/projets/team-weebo/weebodevimage/exploitation");
  expect(other.findAll(".band li")[4]?.text()).toContain("Réservé");
  expect(other.find(`a[href='${CLICKSTACK}']`).exists()).toBe(false);
  api.fetchProject.mockResolvedValue({ ok: true, value: { ...card, operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], changes: [], changeConditions: [], dashboardUrl: "javascript:alert(1)", links: [{ title: "x", url: "javascript:alert(1)" }] } } });
  const evil = await at("/projets/team-weebo/weebodevimage/exploitation");
  expect(evil.find("a[href^='javascript']").exists()).toBe(false);
  expect(evil.text()).toContain("Aucun lien d'exploitation pour ce composant.");
});

test("a brick's Exploitation, for its owner only", async () => {
  const brick: BrickDetail = {
    namespace: "catalog-public",
    global: true,
    warnings: [],
    brick: { namespace: "catalog-public", name: "angos", title: "angos", owner: "weebo_moderator", sync: "Synced", health: "Healthy", link: null },
    build: null,
    operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], changes: [], changeConditions: [], dashboardUrl: "https://clickstack.weebo.poc/search?service=angos", links: [{ title: "Supervision", url: "https://clickstack.weebo.poc/search?service=angos" }] },
  };
  api.fetchBrick.mockResolvedValue({ ok: true, value: brick });
  const owner = await at("/briques/catalog-public/angos/exploitation");
  expect(owner.findAll(".band li")[2]?.text()).toBe("Exploitation (accès restreint)Supervisé");
  expect(owner.find("a[href='https://clickstack.weebo.poc/search?service=angos']").exists()).toBe(true);
  api.fetchBrick.mockResolvedValue({ ok: true, value: { ...brick, operations: null } });
  const other = await at("/briques/catalog-public/angos/exploitation");
  expect(other.findAll(".band li")[2]?.text()).toBe("Exploitation (accès restreint)Réservélisible par la team seulement");
  expect(other.find("a[href='https://clickstack.weebo.poc/search?service=angos']").exists()).toBe(false);
});
