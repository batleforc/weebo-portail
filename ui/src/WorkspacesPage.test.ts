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

const me: Me = { email: "max@weebo.internal", groups: ["weebo_user"], expiresAt: "2026-11-29T22:00:00Z", dashboard: true };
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

test("the home page is « Mes workspaces »: states in words, the diagnostic, the buttons to Che", async () => {
  api.fetchWorkspaces.mockResolvedValue(list([failed, ws("weebo-dotfiles-che"), dormant]));
  const wrapper = await at("");
  expect(api.fetchBricks).not.toHaveBeenCalled();
  expect(wrapper.get("nav [aria-current='page']").text()).toBe("Accueil");
  const rows = wrapper.findAll("li");
  expect(rows).toHaveLength(3);
  expect(rows[0]?.text()).toContain("En échec");
  expect(rows[0]?.text()).toContain("Le volume du workspace n'a pas pu être monté.");
  expect(rows[0]?.get("a[target='_blank']").attributes("href")).toBe(`${CHE}/dashboard/#/ide/dev-ws-max/weebodevimagekubedock`);
  expect(rows[0]?.get("a[target='_blank']").attributes("aria-label")).toBe("Démarrer weebodevimagekubedock dans Che (nouvel onglet)");
  expect(rows[1]?.get("a[target='_blank']").attributes("href")).toBe(`${CHE}/max/weebo-dotfiles-che/3100/`);
  expect(rows[1]?.text()).toContain("En marche");
  expect(rows[2]?.text()).toContain("À surveiller : arrêté depuis longtemps");
  expect(rows[0]?.get("a").attributes("href")).toBe("#/workspaces/weebodevimagekubedock");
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
