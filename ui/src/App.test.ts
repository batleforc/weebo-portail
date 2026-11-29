import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { Brick, BrickPage, Me } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchBricks: vi.fn<(page?: string) => Promise<Result<BrickPage>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "dev@example.com", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: false, selfService: false };

function brick(name: string, sync: string, health: string, link?: string): Brick {
  return { namespace: "catalog-public", name, title: name, owner: "weebo_moderator", sync, health, link: link ?? `https://argo.weebo.poc/applications/argocd/${name}` };
}

function page(items: Brick[], stale = false, updatedAt: string | null = "2026-11-29T20:10:00Z"): Result<BrickPage> {
  return { ok: true, value: { items, next: null, catalog: { stale, updatedAt } } };
}

beforeEach(() => {
  vi.resetAllMocks();
  window.history.replaceState(null, "", "/");
  api.fetchMe.mockResolvedValue({ ok: true, value: me });
});

test("signed out, the page offers to sign in through Dex", async () => {
  api.fetchMe.mockResolvedValue({ ok: false, failure: "signedOut" });
  const wrapper = mount(App);
  await flushPromises();
  expect(wrapper.get("a.action").attributes("href")).toBe("/auth/login");
  expect(api.fetchBricks).not.toHaveBeenCalled();
});

test("a refusal by Dex says the account has no access", async () => {
  window.history.replaceState(null, "", "/?login=denied");
  api.fetchMe.mockResolvedValue({ ok: false, failure: "signedOut" });
  const wrapper = mount(App);
  await flushPromises();
  expect(wrapper.text()).toContain("Votre compte n'a pas accès au portail.");
});

test("bricks that need attention come first, the quiet ones are folded", async () => {
  api.fetchBricks.mockResolvedValue(
    page([brick("auth", "Synced", "Healthy"), brick("eclipse-che-operator", "OutOfSync", "Healthy"), brick("forgejo", "Synced", "Healthy")]),
  );
  const wrapper = mount(App);
  await flushPromises();
  let rows = wrapper.findAll("tbody tr");
  expect(rows).toHaveLength(1);
  expect(rows[0]?.text()).toContain("eclipse-che-operator");
  expect(rows[0]?.text()).toContain("OutOfSync");
  expect(wrapper.text()).toContain("… 2 autres, toutes Synced / Healthy");
  const toggle = wrapper.get("button[aria-controls='bricks-rows']");
  expect(toggle.attributes("aria-expanded")).toBe("false");
  await toggle.trigger("click");
  rows = wrapper.findAll("tbody tr");
  expect(rows).toHaveLength(3);
  expect(toggle.attributes("aria-expanded")).toBe("true");
  expect(wrapper.find(".stale").exists()).toBe(false);
});

test("§6.P.13: an old heartbeat shows the stale banner, dated", async () => {
  api.fetchBricks.mockResolvedValue(page([brick("auth", "Synced", "Healthy")], true));
  const wrapper = mount(App);
  await flushPromises();
  const banner = wrapper.get(".stale");
  expect(banner.attributes("role")).toBe("status");
  expect(banner.text()).toContain("L'opérateur de catalogue n'a rien écrit depuis le");
  // The catalog stays readable under the banner.
  expect(wrapper.findAll("tbody tr")).toHaveLength(1);
});

test("an index never written is stale and undated", async () => {
  api.fetchBricks.mockResolvedValue(page([], true, null));
  const wrapper = mount(App);
  await flushPromises();
  expect(wrapper.get(".stale").text()).toContain("n'a encore rien écrit");
});

test("an unreachable cluster offers to retry", async () => {
  api.fetchBricks.mockResolvedValueOnce({ ok: false, failure: "unavailable" });
  const wrapper = mount(App);
  await flushPromises();
  expect(wrapper.get("[role='alert']").text()).toContain("Le cluster ne répond pas.");
  api.fetchBricks.mockResolvedValueOnce(page([brick("auth", "Synced", "Healthy")]));
  await wrapper.get("[role='alert'] button").trigger("click");
  await flushPromises();
  expect(wrapper.findAll("tbody tr")).toHaveLength(1);
});

test("T9: hostile text stays text, a non-https link is not a link", async () => {
  api.fetchBricks.mockResolvedValue(
    page([{ ...brick("x", "OutOfSync", "Degraded", "javascript:alert(1)"), title: "<script>alert(1)</script>" }]),
  );
  const wrapper = mount(App);
  await flushPromises();
  expect(wrapper.find("tbody script").exists()).toBe(false);
  expect(wrapper.get("tbody th").text()).toBe("<script>alert(1)</script>");
  // The only link of the row is the brick's own card, in the portal.
  expect(wrapper.findAll("tbody a").map((a) => a.attributes("href"))).toEqual(["#/briques/catalog-public/x"]);
});

test("signing out returns to the sign-in panel", async () => {
  api.fetchBricks.mockResolvedValue(page([]));
  api.signOut.mockResolvedValue();
  const wrapper = mount(App);
  await flushPromises();
  await wrapper.get(".who button").trigger("click");
  await flushPromises();
  expect(api.signOut).toHaveBeenCalled();
  expect(wrapper.get("a.action").attributes("href")).toBe("/auth/login");
});
