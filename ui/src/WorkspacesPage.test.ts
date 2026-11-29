// RFC 0009 phases 1 and 2 in the page: the home block, a workspace's card,
// and the refusals. T6: what the cluster wrote is text; T8: the buttons go
// where the API says, Che only.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { BrickPage, HomeBlocks, Me, Workspace, WorkspaceDetail, WorkspaceList } from "./client";
import type { Result } from "./api";

const api = vi.hoisted(() => ({
  fetchMe: vi.fn<() => Promise<Result<Me>>>(),
  fetchBricks: vi.fn<(page?: string) => Promise<Result<BrickPage>>>(),
  fetchWorkspaces: vi.fn<() => Promise<Result<WorkspaceList>>>(),
  fetchHome: vi.fn<() => Promise<Result<HomeBlocks>>>(),
  fetchWorkspace: vi.fn<(name: string) => Promise<Result<WorkspaceDetail>>>(),
  signOut: vi.fn<() => Promise<void>>(),
}));
vi.mock("./api", () => api);

const { default: App } = await import("./App.vue");

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: true, selfService: false };
const HOSTILE = "<script>alert(1)</script><img src=x onerror=alert(2)>";
const MOUNT = "Detected unrecoverable event FailedMount 25 times: MountVolume.MountDevice failed for volume \"pvc-1\"";
const CHE = "https://cde.dev.weebo.poc";

function ws(name: string, over: Partial<Workspace> = {}): Workspace {
  return {
    name,
    phase: "Running",
    state: "running",
    since: "2026-11-29T09:00:00Z",
    message: null,
    checks: [
      { name: "workspace-failed", value: "ok", reason: "NotFailed", message: "" },
      { name: "workspace-dormant", value: "ok", reason: "NotStopped", message: "" },
      { name: "workspace-contract", value: "unknown", reason: "NotWritten", message: "" },
    ],
    diagnostics: [],
    open: { kind: "ide", url: `${CHE}/max/${name}/3100/` },
    ...over,
  };
}

const failed = ws("weebodevimagekubedock", {
  phase: "Failed",
  state: "failed",
  message: MOUNT,
  checks: [{ name: "workspace-failed", value: "todo", reason: "Failed", message: "" }],
  diagnostics: [{ name: "volume-mount-failed", source: "message", raw: MOUNT }],
  open: { kind: "start", url: `${CHE}/dashboard/#/ide/dev-ws-max/weebodevimagekubedock` },
});
const dormant = ws("weebo-si", {
  phase: "Stopped",
  state: "stopped",
  checks: [{ name: "workspace-dormant", value: "watch", reason: "Dormant", message: "stopped since 2026-10-19T09:00:00Z" }],
  open: { kind: "start", url: `${CHE}/dashboard/#/ide/dev-ws-max/weebo-si` },
});

function list(items: Workspace[]): Result<WorkspaceList> {
  return { ok: true, value: { namespace: "dev-ws-max", cheUrl: CHE, items, truncated: false } };
}

function detail(w: Workspace, over: Partial<WorkspaceDetail> = {}): Result<WorkspaceDetail> {
  return {
    ok: true,
    value: {
      workspace: w,
      namespace: "dev-ws-max",
      contractReason: null,
      dwocPin: null,
      imageRewrite: "tools=quay.io/devfile/universal-developer-image",
      requested: { networkProfiles: ["dev-registries"], teamTools: [], endpointAccess: [] },
      events: [],
      ...over,
    },
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  api.fetchMe.mockResolvedValue({ ok: true, value: me });
  api.fetchHome.mockResolvedValue({ ok: false, failure: "notFound" });
});

async function at(hash: string): Promise<ReturnType<typeof mount>> {
  window.history.replaceState(null, "", `/${hash}`);
  const wrapper = mount(App);
  await flushPromises();
  return wrapper;
}

test("the home page: what blocks first, then « Mes workspaces »; states in words, buttons to Che", async () => {
  api.fetchWorkspaces.mockResolvedValue(list([failed, ws("weebo-dotfiles-che"), dormant]));
  const wrapper = await at("");
  expect(api.fetchBricks).not.toHaveBeenCalled();
  expect(wrapper.get("nav [aria-current='page']").text()).toBe("Accueil");
  // The queue: the failed one first, with its diagnostic; the healthy one is not there.
  const queue = wrapper.findAll(".queue li");
  expect(queue.map((r) => r.get(".name").text())).toEqual(["weebodevimagekubedock", "weebo-si"]);
  expect(queue[0]?.text()).toContain("À faire");
  expect(queue[0]?.text()).toContain("Le volume du workspace n'a pas pu être monté.");
  expect(queue[0]?.get("a[target='_blank']").attributes("href")).toBe(`${CHE}/dashboard/#/ide/dev-ws-max/weebodevimagekubedock`);
  expect(queue[0]?.get("a[target='_blank']").attributes("aria-label")).toBe("Démarrer weebodevimagekubedock dans Che (nouvel onglet)");
  expect(queue[1]?.text()).toContain("À surveiller");
  expect(queue[1]?.text()).toContain("arrêté depuis longtemps");
  expect(queue[0]?.get("a").attributes("href")).toBe("#/workspaces/weebodevimagekubedock");
  // The rail: every workspace, its state, its button.
  const rail = wrapper.findAll("[aria-labelledby='workspaces-title'] li");
  expect(rail).toHaveLength(3);
  expect(rail[0]?.text()).toContain("En échec");
  expect(rail[1]?.text()).toContain("En marche");
  expect(rail[1]?.get("a[target='_blank']").attributes("href")).toBe(`${CHE}/max/weebo-dotfiles-che/3100/`);
  expect(document.title).toBe("Accueil · Weebo-SI");
});

test("no workspace: one line, and the way to Che", async () => {
  api.fetchWorkspaces.mockResolvedValue({ ok: true, value: { namespace: null, cheUrl: CHE, items: [], truncated: false } });
  const wrapper = await at("");
  expect(wrapper.text()).toContain("Aucun workspace.");
  expect(wrapper.get(`a[href='${CHE}']`).text()).toContain("Ouvrir Che");
});

test("the dashboard off, the home page stays the bricks", async () => {
  api.fetchMe.mockResolvedValue({ ok: true, value: { ...me, dashboard: false } });
  api.fetchBricks.mockResolvedValue({ ok: true, value: { items: [], next: null, catalog: { stale: false, updatedAt: null } } });
  const wrapper = await at("");
  expect(api.fetchWorkspaces).not.toHaveBeenCalled();
  expect(api.fetchBricks).toHaveBeenCalled();
  expect(wrapper.find("a[href='#/']").exists()).toBe(false);
});

test("a failed workspace's card: the sentence above the raw message, the platform's notes", async () => {
  api.fetchWorkspace.mockResolvedValue(detail(failed));
  const wrapper = await at("#/workspaces/weebodevimagekubedock");
  expect(api.fetchWorkspace).toHaveBeenCalledWith("weebodevimagekubedock");
  const diagnosis = wrapper.get(".diagnosis");
  const text = diagnosis.text();
  expect(text.indexOf("Le volume du workspace n'a pas pu être monté.")).toBeLessThan(text.indexOf("Message du cluster"));
  expect(text).toContain("Réessayez ; si cela persiste, prévenez un admin.");
  expect(diagnosis.get("pre").text()).toBe(MOUNT);
  expect(diagnosis.get("pre").attributes("tabindex")).toBe("0");
  expect(wrapper.text()).toContain("contrat de plateforme inconnu (contrôle pas encore actif)");
  expect(wrapper.text()).toContain("quay.io/devfile/universal-developer-image");
  expect(wrapper.text()).toContain("profils réseau : dev-registries");
  expect(wrapper.get("a.action").text()).toContain("Démarrer");
  expect(document.title).toBe("weebodevimagekubedock · Weebo-SI");
});

test("T6: a hostile message and event are text, nothing runs", async () => {
  const evil = ws("evil", { message: HOSTILE, diagnostics: [{ name: "volume-mount-failed", source: "event", raw: `FailedMount: ${HOSTILE}` }] });
  api.fetchWorkspace.mockResolvedValue(
    detail(evil, { events: [{ kind: "Warning", reason: "FailedMount", message: HOSTILE, at: "2026-11-29T10:00:00Z" }], dwocPin: HOSTILE }),
  );
  const wrapper = await at("#/workspaces/evil");
  expect(wrapper.find("script").exists()).toBe(false);
  expect(wrapper.find("img").exists()).toBe(false);
  expect(wrapper.html()).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
  expect(wrapper.findAll("pre").map((p) => p.text())).toEqual([`FailedMount: ${HOSTILE}`, HOSTILE]);
});

test("another user's workspace is a 404 panel; a silent cluster says so", async () => {
  api.fetchWorkspace.mockResolvedValue({ ok: false, failure: "notFound" });
  const wrapper = await at("#/workspaces/theirs");
  expect(wrapper.get("[role='alert']").text()).toContain("vous n'y avez pas accès");
  api.fetchWorkspaces.mockResolvedValue({ ok: false, failure: "unavailable" });
  const down = await at("");
  expect(down.get("[role='alert']").text()).toContain("Vos workspaces ne sont pas lisibles pour le moment.");
});

// RFC 0009 phase 3: the volume's filling, read « environ », and the quotas.
const volumeCheck = (value: "watch" | "ok" | "unknown", reason: string) => ({ name: "workspace-volume", value, reason, message: "" });
const full = ws("weebo-dotfiles-che", {
  checks: [...ws("x").checks, volumeCheck("watch", "AlmostFull")],
  volume: { pvc: "storage-workspace3c4d", size: 10737418240, percent: 93 },
});

test("§6.P.4: a volume past the threshold is « à surveiller » before it fails; unknown says so; off shows nothing", async () => {
  const unknown = ws("weebo-si", { checks: [...ws("x").checks, volumeCheck("unknown", "NoUsage")] });
  api.fetchWorkspaces.mockResolvedValue(list([full, unknown, ws("off")]));
  const wrapper = await at("");
  const rail = wrapper.findAll("[aria-labelledby='workspaces-title'] li");
  expect(rail[0]?.text()).toContain("volume ≈environ 93 %");
  expect(rail[0]?.findAll("[aria-hidden='true']").some((e) => e.text() === "≈")).toBe(true);
  expect(rail[1]?.text()).toContain("volume : inconnu");
  expect(rail[2]?.text()).not.toContain("volume");
  const queue = wrapper.findAll(".queue li");
  expect(queue).toHaveLength(1);
  expect(queue[0]?.text()).toContain("À surveiller");
  expect(queue[0]?.text()).toContain("le volume est presque plein");
});

test("the card shows the volume of its size and the namespace's quotas, as text", async () => {
  api.fetchWorkspace.mockResolvedValue(
    detail(full, {
      quota: [
        { resource: "requests.storage", used: "20Gi", hard: "100Gi" },
        { resource: "pods", used: "0", hard: "20" },
        { resource: "<img src=x onerror=alert(1)>", used: "1", hard: "2" },
      ],
    }),
  );
  const wrapper = await at("#/workspaces/weebo-dotfiles-che");
  const facts = wrapper.get(".facts").text();
  expect(facts).toContain("Volume≈environ 93 % de 10 Gio");
  expect(facts).toContain("stockage 20 Gio / 100 Gio · pods 0 / 20");
  expect(wrapper.find(".facts img").exists()).toBe(false);
  api.fetchWorkspace.mockResolvedValue(detail(ws("off")));
  const off = await at("#/workspaces/off");
  expect(off.get(".facts").text()).not.toContain("Quotas du namespace");
});
