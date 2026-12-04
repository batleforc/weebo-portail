// The portal's API through the generated HeyApi client (weebo-api-contract).
// Every failure becomes one of a few states the page knows how to show.

import { cloneCheck, getComponent, getComponentPanel, getDaily, getDashboard, getIdentity, getMe, getResource, getWorkspace, listComponents, listOffers, listResources, listWorkspaces, logout, openPathPullRequest, openPullRequest, renderOffer, renderPath, teamTodo } from "./client";
import { client } from "./client/client.gen";
import type { Brick, BrickDetail, CloneCheck, BrickPage, Daily, FieldProblem, HomeBlocks, Identity, LinkView, Me, PanelView, Project, ProjectPage, PullRequestStart, RenderError, RenderRequest, Rendered, SelfServicePage, TeamTodo, WorkspaceDetail, WorkspaceList } from "./client";

// Same origin: the session cookie travels by itself (HttpOnly, never read here).
client.setConfig({ baseURL: window.location.origin });

export type Failure = "signedOut" | "notFound" | "unavailable" | "internal";

export type Result<T> = { ok: true; value: T } | { ok: false; failure: Failure };

function failureOf(status: number | undefined): Failure {
  if (status === undefined) {
    return "unavailable";
  }
  if (status === 401) {
    return "signedOut";
  }
  if (status === 404) {
    return "notFound";
  }
  if (status === 503 || status === 504) {
    return "unavailable";
  }
  return "internal";
}

export async function fetchMe(): Promise<Result<Me>> {
  const res = await getMe();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

export async function fetchIdentity(): Promise<Result<Identity>> {
  const res = await getIdentity();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

export async function fetchBricks(page?: string): Promise<Result<BrickPage>> {
  const res = await listResources(page === undefined ? {} : { query: { continue: page } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

/** Up to `pages` pages of bricks (RFC 0014 §4.2: 5), to resolve `resource:` references. */
export async function fetchBrickPages(pages = 5): Promise<Result<{ items: Brick[]; more: boolean }>> {
  const items: Brick[] = [];
  let next: string | undefined;
  for (let i = 0; i < pages; i++) {
    const page = await fetchBricks(next);
    if (!page.ok) {
      return page;
    }
    items.push(...page.value.items);
    next = page.value.next ?? undefined;
    if (next === undefined) {
      return { ok: true, value: { items, more: false } };
    }
  }
  return { ok: true, value: { items, more: true } };
}

export async function fetchProjects(): Promise<Result<ProjectPage>> {
  const res = await listComponents();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

export async function fetchProject(namespace: string, name: string): Promise<Result<Project>> {
  const res = await getComponent({ path: { namespace, name } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  // A malformed path is a page that does not exist.
  const status = res.response?.status;
  return { ok: false, failure: failureOf(status === 400 ? 404 : status) };
}

/** A plugin's tab of a project (RFC 0020 §6.4), `key` being `<plugin>.<tab>`. */
export async function fetchPanel(namespace: string, name: string, key: string): Promise<Result<PanelView>> {
  const [plugin = "", tab = ""] = key.split(".");
  const res = await getComponentPanel({ path: { namespace, name, plugin, tab } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

/** A brick's card, with its Build tab when the viewer may read it. */
export async function fetchBrick(namespace: string, name: string): Promise<Result<BrickDetail>> {
  const res = await getResource({ path: { namespace, name } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  const status = res.response?.status;
  return { ok: false, failure: failureOf(status === 400 ? 404 : status) };
}

/** Blocks 2 and 3 of the home page (RFC 0009 §4.2). */
export async function fetchHome(): Promise<Result<HomeBlocks>> {
  const res = await getDashboard();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

/** The message and the memes of the day (empty when the admin set none). */
export async function fetchDaily(): Promise<Result<Daily>> {
  const res = await getDaily();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

/** A team's « à faire » page; `notFound` for anyone not in the team. */
export async function fetchTeamTodo(team: string): Promise<Result<TeamTodo>> {
  const res = await teamTodo({ path: { team } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  const status = res.response?.status;
  return { ok: false, failure: failureOf(status === 400 ? 404 : status) };
}

/** The viewer's workspaces, read in their own namespace with their token. */
export async function fetchWorkspaces(): Promise<Result<WorkspaceList>> {
  const res = await listWorkspaces();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

/** One of the viewer's workspaces; `notFound` for anyone else's. */
export async function fetchWorkspace(name: string): Promise<Result<WorkspaceDetail>> {
  const res = await getWorkspace({ path: { name } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  const status = res.response?.status;
  return { ok: false, failure: failureOf(status === 400 ? 404 : status) };
}

export type CloneResult = { ok: true; value: CloneCheck } | { ok: false; failure: Failure | "tooMany" };

/** « Vérifier le clone »: read on this click only, never on display (RFC 0009 §4.2). */
export async function fetchCloneCheck(name: string): Promise<CloneResult> {
  const res = await cloneCheck({ path: { name } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  const status = res.response?.status;
  return { ok: false, failure: status === 429 ? "tooMany" : failureOf(status === 400 ? 404 : status) };
}

/** The offers of the viewer's teams (RFC 0010 §4.4). */
export async function fetchOffers(): Promise<Result<SelfServicePage>> {
  const res = await listOffers();
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
}

function isRenderError(e: unknown): e is RenderError {
  return typeof e === "object" && e !== null && "error" in e && typeof e.error === "string" && "fields" in e && Array.isArray(e.fields);
}

/** A refused render: field errors, or a code (and an offer's reason). */
export type RenderRefusal =
  | { kind: "fields"; fields: FieldProblem[]; step?: string | undefined }
  | { kind: "code"; code: string; reason?: string | undefined; step?: string | undefined };

/**
 * The object of an offer, built and checked by the server; nothing is
 * written. The browser sends the `Origin` the server's guard wants (T7).
 */
export async function renderSelfService(body: RenderRequest): Promise<{ ok: true; value: Rendered } | { ok: false; error: RenderRefusal }> {
  const res = await renderOffer({ body });
  return res.data !== undefined ? { ok: true, value: res.data } : { ok: false, error: refusalOf(res.error, res.response?.status) };
}

function refusalOf(err: unknown, status: number | undefined): RenderRefusal {
  if (isRenderError(err)) {
    if ((err.error === "invalid_field" || err.error === "schema") && err.fields.length > 0) {
      return { kind: "fields", fields: err.fields, step: err.step ?? undefined };
    }
    return { kind: "code", code: err.error, reason: err.reason ?? undefined, step: err.step ?? undefined };
  }
  return { kind: "code", code: status === 429 ? "too_many_requests" : failureOf(status) };
}

/**
 * Phase 2 (RFC 0010 §4.2): the server validates, sets the flow cookie and
 * answers Forgejo's authorization URL, which the page then follows.
 */
export async function startPullRequest(body: RenderRequest): Promise<{ ok: true; value: PullRequestStart } | { ok: false; error: RenderRefusal }> {
  const res = await openPullRequest({ body });
  return res.data !== undefined ? { ok: true, value: res.data } : { ok: false, error: refusalOf(res.error, res.response?.status) };
}

type PathAsk = { offer: string; team: string; values: Record<string, string> };

/**
 * A path (RFC 0012) asked like an offer (`offer` is the path's id): the
 * steps' objects as one result, their files side by side, and the links.
 */
export async function renderSelfServicePath(body: PathAsk): Promise<{ ok: true; value: Rendered; links: LinkView[] } | { ok: false; error: RenderRefusal }> {
  const res = await renderPath({ body: { path: body.offer, team: body.team, values: body.values } });
  if (res.data === undefined) {
    return { ok: false, error: refusalOf(res.error, res.response?.status) };
  }
  const { path, team, steps, links } = res.data;
  const value: Rendered = {
    offer: path,
    team,
    yaml: steps.map((x) => `# ${x.file}\n${x.yaml.trimEnd()}\n`).join("---\n"),
    file: steps.map((x) => x.file).join(", "),
    teamRepo: steps[0]?.teamRepo ?? "",
    newFileUrl: steps[0]?.newFileUrl ?? null,
    notChecked: [...new Set(steps.flatMap((x) => x.notChecked))],
  };
  return { ok: true, value, links };
}

/** Phase 2 for a path: one pull request, one commit, a file per step. */
export async function startPathPullRequest(body: PathAsk): Promise<{ ok: true; value: PullRequestStart } | { ok: false; error: RenderRefusal }> {
  const res = await openPathPullRequest({ body: { path: body.offer, team: body.team, values: body.values } });
  return res.data !== undefined ? { ok: true, value: res.data } : { ok: false, error: refusalOf(res.error, res.response?.status) };
}

export async function signOut(): Promise<void> {
  await logout();
}
