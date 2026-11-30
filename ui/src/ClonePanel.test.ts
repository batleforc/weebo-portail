// RFC 0009 phase 4 in the page: « Vérifier le clone » is offered in the home
// queue on every workspace there that has a pod (and on every workspace's
// card), put forward when the volume is almost full,
// reads only on a click, and shows the sentence above the log. T6: the log
// is text. §4.3: refusals and the 429 say what to do.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { Brick, HomeBlocks, Workspace, WorkspaceList } from "./client";
import type { CloneResult } from "./api";
import { alertRows, filterQueue, queueOf, tabOf, teamsOf } from "./queue";

const api = vi.hoisted(() => ({
  fetchCloneCheck: vi.fn<(name: string) => Promise<CloneResult>>(),
}));
vi.mock("./api", () => api);

const { default: HomeQueue } = await import("./components/HomeQueue.vue");
const { default: ClonePanel } = await import("./components/ClonePanel.vue");

const CHE = "https://cde.dev.weebo.poc";
const HOSTILE = "<script>alert(1)</script><img src=x onerror=alert(2)>";

function ws(name: string, over: Partial<Workspace> = {}): Workspace {
  return {
    name,
    mirror: false,
    phase: "Running",
    state: "running",
    since: null,
    message: null,
    checks: [],
    diagnostics: [],
    open: { kind: "ide", url: `${CHE}/max/${name}/3100/` },
    ...over,
  };
}

beforeEach(() => {
  vi.resetAllMocks();
});

test("offered where there is a pod, put forward on a full volume; nothing read on display", async () => {
  const full = ws("full", { checks: [{ name: "workspace-volume", value: "watch", reason: "AlmostFull", message: "" }] });
  const failed = ws("failed", { phase: "Failed", state: "failed", checks: [{ name: "workspace-failed", value: "todo", reason: "Failed", message: "" }] });
  const stopped = ws("stopped", {
    phase: "Stopped",
    state: "stopped",
    checks: [{ name: "workspace-dormant", value: "watch", reason: "Dormant", message: "" }],
    open: { kind: "start", url: `${CHE}/dashboard/#/ide/dev-ws-max/stopped` },
  });
  const list: WorkspaceList = { namespace: "dev-ws-max", cheUrl: CHE, items: [full, failed, ws("plain"), stopped], truncated: false };
  const wrapper = mount(HomeQueue, { props: { rows: queueOf(list.items, undefined, "En échec"), truncated: false } });
  await flushPromises();
  // À faire first; a healthy workspace is not in the queue.
  const rows = wrapper.findAll("tbody tr");
  expect(rows.map((r) => r.get(".name a").text())).toEqual(["failed", "full", "stopped"]);
  expect(rows[0]?.get("button").classes()).not.toContain("emphasised");
  expect(rows[1]?.get("button").attributes("aria-label")).toBe("Vérifier le clone de full");
  expect(rows[1]?.get("button").classes()).toContain("emphasised");
  expect(rows[2]?.find("button").exists()).toBe(false);
  expect(api.fetchCloneCheck).not.toHaveBeenCalled();
});

test("§6.P.3, T6: the sentence, then the masked log as text, in a live region", async () => {
  const log = `fatal: write error: No space left on device\nhttps://***@host/repo\n${HOSTILE}`;
  api.fetchCloneCheck.mockResolvedValue({ ok: true, value: { outcome: "read", container: "project-clone", diagnostic: "clone-volume-full", log } });
  const wrapper = mount(ClonePanel, { props: { name: "full", emphasised: true } });
  await wrapper.get("button").trigger("click");
  await flushPromises();
  expect(api.fetchCloneCheck).toHaveBeenCalledWith("full");
  // Only the sentence is announced; the log follows, outside the live region.
  const live = wrapper.get("[aria-live='polite']");
  expect(live.text()).toContain("Le clone du projet a échoué : le volume est plein.");
  expect(live.text()).toContain("Libérez de l'espace ou demandez un volume plus grand.");
  expect(live.find("pre").exists()).toBe(false);
  const text = wrapper.text();
  expect(text.indexOf("Le clone du projet a échoué")).toBeLessThan(text.indexOf("Fin du log de « project-clone » pour full"));
  expect(text).toContain("lu avec votre compte, non conservé");
  expect(wrapper.get("pre").text()).toBe(log);
  expect(wrapper.get("pre").attributes("tabindex")).toBe("0");
  expect(wrapper.find("script").exists()).toBe(false);
  expect(wrapper.find("img").exists()).toBe(false);
});

test("nothing known: the log under one line; refusals and the 429 in words", async () => {
  const cases: [CloneResult, string][] = [
    [{ ok: true, value: { outcome: "read", container: "project-clone", diagnostic: null, log: "Cloning…\ndone" } }, "Aucune erreur connue dans le log du clone."],
    [{ ok: true, value: { outcome: "read", container: "project-clone", diagnostic: null, log: "" } }, "Le log du clone est vide."],
    [{ ok: true, value: { outcome: "refused", container: "project-clone", diagnostic: null, log: null } }, "Vos droits ne permettent pas de lire ce log."],
    [{ ok: true, value: { outcome: "gone", container: "project-clone", diagnostic: null, log: null } }, "Le log n'est plus disponible : relancez le workspace, puis cherchez la cause."],
    [{ ok: true, value: { outcome: "noClone", container: "project-clone", diagnostic: null, log: null } }, "ne clone aucun projet"],
    [{ ok: false, failure: "tooMany" }, "Trop de vérifications : réessayez dans une minute."],
    [{ ok: false, failure: "unavailable" }, "Le cluster ne répond pas"],
  ];
  for (const [result, want] of cases) {
    api.fetchCloneCheck.mockResolvedValue(result);
    const wrapper = mount(ClonePanel, { props: { name: "w", emphasised: false } });
    await wrapper.get("button").trigger("click");
    await flushPromises();
    expect(wrapper.get("[aria-live='polite']").text()).toContain(want);
  }
});

test("RFC 0018: a runbook check is read in the Exploitation tab, « à surveiller »", () => {
  const c = { name: "runbook", value: "watch" as const, reason: "RunbookMissing", message: "no runbook" };
  expect(tabOf(c)).toBe("exploitation");
  const rows = queueOf([], { todo: [{ namespace: "team-weebo", name: "weebo-notify", checks: [c] }], truncated: false, alerts: { items: [], silent: [], truncated: false } }, "En échec");
  expect(rows).toHaveLength(1);
  expect(rows[0]).toMatchObject({ kind: "check", level: "watch", tab: "exploitation" });
  const wrapper = mount(HomeQueue, { props: { rows, truncated: false } });
  expect(wrapper.get("tbody tr").text()).toContain("aucun runbook déclaré");
});

// RFC 0018 phase 4: the Team filter of « Ce qui bloque ».
function brick(name: string, health: string, sync = "Synced"): Brick {
  return { namespace: "catalog-public", name, title: name, owner: "weebo_moderator", sync, health };
}
const bricks = [brick("dex", "Degraded", "OutOfSync"), brick("traefik", "Healthy", "OutOfSync"), brick("forgejo", "Healthy")];
const blocks: HomeBlocks = {
  todo: [
    { namespace: "team-weebo", name: "weebo-notify", checks: [{ name: "runbook", value: "watch", reason: "RunbookMissing", message: "" }] },
    { namespace: "team-mobile", name: "app", checks: [{ name: "argocd", value: "todo", reason: "Degraded", message: "" }] },
  ],
  truncated: false,
  alerts: { items: [], silent: [], truncated: false },
};

test("bricks are absent by default, present under « plateforme », Degraded à faire", () => {
  const rows = queueOf([ws("broken", { state: "failed" })], blocks, "En échec");
  expect(rows.some((r) => r.kind === "brick")).toBe(false);
  expect(filterQueue(rows, bricks, { kind: "all" })).toEqual(rows);
  const platform = filterQueue(rows, bricks, { kind: "platform" });
  expect(platform.map((r) => [r.kind, r.level])).toEqual([
    ["workspace", "todo"],
    ["brick", "todo"],
    ["brick", "watch"],
  ]);
  expect(teamsOf(rows)).toEqual(["mobile", "weebo"]);
});

test("a team filter keeps the person's workspaces and that team's rows", () => {
  const rows = queueOf([ws("broken", { state: "failed" })], blocks, "En échec");
  const weebo = filterQueue(rows, bricks, { kind: "team", team: "weebo" });
  expect(weebo.map((r) => r.key)).toEqual(["w/broken", "c/team-weebo/weebo-notify/runbook"]);
});

test("the table: a native select named Team, the count follows the filter, the empty filter in words", async () => {
  const rows = queueOf([], blocks, "En échec");
  const wrapper = mount(HomeQueue, { props: { rows, truncated: false, bricks } });
  const select = wrapper.get("label.team select");
  expect(wrapper.get("label.team").text()).toContain("Team");
  expect(select.findAll("option").map((o) => o.text())).toEqual(["toutes", "mobile", "weebo", "plateforme"]);
  expect(wrapper.get("[role='status']").text()).toBe("1 à faire · 1 à surveiller");
  await select.setValue("platform");
  expect(wrapper.get("[role='status']").text()).toBe("1 à faire · 1 à surveiller");
  expect(wrapper.findAll("tbody tr").map((r) => r.get(".name").text())).toEqual(["dexbrique", "traefikbrique"]);
  expect(wrapper.get("tbody tr").text()).toContain("Degraded · OutOfSync");
  const empty = mount(HomeQueue, { props: { rows: [], truncated: false, bricks: [] } });
  await empty.get("select").setValue("platform");
  expect(empty.get("[role='status']").text()).toBe("Aucune brique ne demande d'attention.");
});

// RFC 0019 §4.5: the alert and source rows, under the filter of RFC 0018.
const AT = "2026-11-30T09:12:00Z";
function alert(team: string | null, name: string, severity: "critical" | "warning" | "info" | "unknown", stale = false) {
  return {
    namespace: team === null ? "catalog-public" : `team-${team}`,
    name: team === null ? "dex" : "weebo-portail",
    kind: team === null ? ("brick" as const) : ("project" as const),
    team,
    alert: { source: "am", name, severity, since: AT, summary: null, link: null, stale },
  };
}
const withAlerts: HomeBlocks = {
  todo: [],
  truncated: false,
  alerts: {
    items: [
      alert("weebo", "HighErrorRate", "critical"),
      alert("weebo", "QueueLag", "warning", true),
      alert("mobile", "DiskSlow", "unknown"),
      alert("weebo", "JustSaying", "info"),
      alert(null, "DexLatencyHigh", "warning"),
    ],
    silent: ["grafana"],
    truncated: false,
  },
};

test("critical à faire, warning and unknown à surveiller, info never; a silent source is a row", () => {
  const rows = queueOf([], withAlerts, "En échec");
  expect(rows.map((r) => [r.kind, r.level])).toEqual([
    ["alert", "todo"],
    ["alert", "watch"],
    ["alert", "watch"],
    ["source", "watch"],
  ]);
  const wrapper = mount(HomeQueue, { props: { rows, truncated: false } });
  const lines = wrapper.findAll("tbody tr").map((r) => r.text());
  expect(lines[0]).toContain("critique HighErrorRate (am)");
  expect(lines[0]).toContain("Voir l'onglet");
  expect(lines[1]).toContain("avertissement QueueLag (am) (pas à jour)");
  expect(lines[3]).toContain("source d'alertes injoignable");
  expect(wrapper.text()).not.toContain("JustSaying");
  expect(wrapper.get("tbody tr a").attributes("href")).toBe("/projets/team-weebo/weebo-portail/exploitation");
});

test("the platform's alerts are hidden by default, shown under « plateforme »; a team filter keeps its own", () => {
  const rows = queueOf([], withAlerts, "En échec");
  expect(rows.some((r) => r.kind === "alert" && r.a.team === null)).toBe(false);
  const platform = alertRows(withAlerts, true);
  const under = filterQueue(rows, [], { kind: "platform" }, platform);
  expect(under.flatMap((r) => (r.kind === "alert" ? [r.a.alert.name] : []))).toEqual(["DexLatencyHigh"]);
  const mobile = filterQueue(rows, [], { kind: "team", team: "mobile" }, platform);
  expect(mobile.map((r) => r.key)).toEqual(["a/team-mobile/weebo-portail/am/DiskSlow"]);
});
