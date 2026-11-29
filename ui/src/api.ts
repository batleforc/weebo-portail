// The portal's API through the generated HeyApi client (weebo-api-contract).
// Every failure becomes one of a few states the page knows how to show.

import { cloneCheck, getComponent, getDashboard, getMe, getResource, getWorkspace, listComponents, listResources, listWorkspaces, logout, teamTodo } from "./client";
import { client } from "./client/client.gen";
import type { BrickDetail, CloneCheck, BrickPage, HomeBlocks, Me, Project, ProjectPage, TeamTodo, WorkspaceDetail, WorkspaceList } from "./client";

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

export async function fetchBricks(page?: string): Promise<Result<BrickPage>> {
  const res = await listResources(page === undefined ? {} : { query: { continue: page } });
  if (res.data !== undefined) {
    return { ok: true, value: res.data };
  }
  return { ok: false, failure: failureOf(res.response?.status) };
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

export async function signOut(): Promise<void> {
  await logout();
}
