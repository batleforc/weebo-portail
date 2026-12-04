// RFC 0020 phase 3 in the page: a plugin's tab on the project's card,
// shown only when the API lists it as read (`panels`) and `/me` knows the
// plugin; its blocks rendered as text (T4), a link only when https.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { PanelView, PluginView, Project } from "./client";
import type { Result } from "./api";
import { parseRoute, projectHref } from "./route";

const api = vi.hoisted(() => ({
  fetchPanel: vi.fn<(ns: string, name: string, key: string) => Promise<Result<PanelView>>>(),
}));
vi.mock("./api", () => api);

const { default: ProjectCard } = await import("./components/ProjectCard.vue");

const project: Project = {
  namespace: "team-weebo",
  name: "weebo-portail",
  team: "weebo",
  ready: true,
  reason: "Ready",
  message: "confirmed",
  visibility: "team",
  sharedWith: [],
  warnings: [],
  tags: [],
  links: [],
  locations: [],
  deployments: [],
  checks: [{ name: "test-gate", value: "todo", reason: "GateFailed", message: "m" }],
  technologies: [],
  eolShown: false,
  interfaces: [],
  exposedHosts: [],
  operations: null,
  panels: ["test.panel"],
};
const plugins: PluginView[] = [{ id: "test", title: "Test", tabs: [{ id: "panel", title: "Qualité" }] }];

const panel: PanelView = {
  observedAt: "2026-12-04T10:00:00Z",
  source: "sonarqube",
  error: null,
  blocks: [
    { type: "text", title: "Note", body: "<b>pas du HTML</b>", items: [], columns: [], rows: [], checks: [] },
    {
      type: "links",
      title: null,
      body: null,
      items: [
        { label: "ok", value: null, unit: null, url: "https://sonar.weebo.poc/p" },
        { label: "ko", value: null, unit: null, url: "javascript:alert(1)" },
      ],
      columns: [],
      rows: [],
      checks: [],
    },
    { type: "table", title: "Règles", body: null, items: [], columns: ["Règle"], rows: [[{ text: "r1", url: null }]], checks: [] },
    { type: "checks", title: null, body: null, items: [], columns: [], rows: [], checks: ["test-gate"] },
    { type: "stamp", title: null, body: null, items: [], columns: [], rows: [], checks: [] },
  ],
};

beforeEach(() => {
  api.fetchPanel.mockReset();
});

test("a read plugin tab is in the band after the core ones, its blocks as text", async () => {
  api.fetchPanel.mockResolvedValue({ ok: true, value: panel });
  const w = mount(ProjectCard, { props: { project, plugins } });
  await flushPromises();
  const cells = w.findAll(".band li");
  expect(cells).toHaveLength(6);
  expect(cells[5]?.text()).toContain("Qualité");
  expect(cells[5]?.get("a").attributes("href")).toBe("/projets/team-weebo/weebo-portail/test.panel");
  expect(api.fetchPanel).toHaveBeenCalledWith("team-weebo", "weebo-portail", "test.panel");
  const sec = w.get("[id='sec-test.panel']");
  expect(sec.text()).toContain("<b>pas du HTML</b>");
  expect(sec.find("b").exists()).toBe(false);
  expect(sec.find("a[href='https://sonar.weebo.poc/p']").exists()).toBe(true);
  expect(sec.find("a[href^='javascript']").exists()).toBe(false);
  expect(sec.text()).toContain("ko");
  expect(sec.get("table caption").text()).toBe("Règles");
  expect(sec.text()).toContain("test-gate");
  expect(sec.text()).toContain("dans sonarqube");
});

test("a tab not read, or of a plugin /me does not list, is not shown", () => {
  expect(mount(ProjectCard, { props: { project: { ...project, panels: [] }, plugins } }).findAll(".band li")).toHaveLength(5);
  expect(mount(ProjectCard, { props: { project } }).findAll(".band li")).toHaveLength(5);
  expect(api.fetchPanel).not.toHaveBeenCalled();
});

test("refused on the way: said in words, not an empty tab", async () => {
  api.fetchPanel.mockResolvedValue({ ok: false, failure: "notFound" });
  const w = mount(ProjectCard, { props: { project, plugins } });
  await flushPromises();
  expect(w.get("[id='sec-test.panel']").text()).toContain("Onglet illisible");
});

test("a plugin tab has an address", () => {
  expect(parseRoute("/projets/team-weebo/weebo-portail/test.panel")).toEqual({ page: "project", namespace: "team-weebo", name: "weebo-portail", tab: "test.panel" });
  expect(projectHref("team-weebo", "weebo-portail", "test.panel")).toBe("/projets/team-weebo/weebo-portail/test.panel");
  expect(parseRoute("/projets/team-weebo/weebo-portail/x.y.z").page).toBe("projects");
});
