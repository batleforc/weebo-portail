// Real addresses (RFC 0015 §4.2): `portal-http` serves `index.html` for any
// path outside /api, /auth, /scalar and /assets, and the page reads its place
// from `location.pathname` and `location.search`. The old `/…` addresses are
// read the same way once, then rewritten (`navigation.ts`).
//   /                                          → home: « Mon périmètre » if the dashboard is on, else the bricks
//   /ce-qui-bloque                           → home, at « Ce qui bloque » (RFC 0013)
//   /briques                                 → the bricks
//   /workspaces                              → my workspaces, a facet of the catalogue (RFC 0013)
//   /workspaces/<name>                       → one of my workspaces
//   /projets[?team=<team>]                   → the projects, those of one team (RFC 0013)
//   /projets/<namespace>/<name>[/<tab>]      → one project, its tab; a plugin's is `<plugin>.<tab>` (RFC 0020)
//   /briques/<namespace>/<name>[/build|/exploitation] → one brick, its tab
//   /graphe[?par=system][&groupe=<g>][&vue=tableau] → the overview, one node per team or system (RFC 0015)
//   /graphe/<namespace>/<name>[?profondeur=2][&vue=tableau] → centred on a project
//   /graphe/briques/<namespace>/<name>[…]     → centred on a brick
//   /deploiements                            → one row per Argo CD Application (RFC 0017)
//   /teams/<team>/a-faire                    → what a team has to do
//   /self-service[/<offer>]                  → the offers, one offer's form (RFC 0010)
//   /me                                      → my account: the token and the apiserver's view of it

/** In the order of RFC 0008 §4.5: Code, Build, Interfaces, Déploiement, Exploitation. */
export type CoreTab = "code" | "build" | "interfaces" | "deploiement" | "exploitation";
/** Then a plugin's tab (RFC 0020 §6.4), by its key `<plugin>.<tab>`, as in `spec.tabs`. */
export type Tab = CoreTab | `${string}.${string}`;
export type BrickTab = "deploiement" | "build" | "exploitation";
export type GraphView = "graph" | "table";
export type GraphBy = "team" | "system";

const TABS: readonly string[] = ["code", "build", "interfaces", "deploiement", "exploitation"];

export type Route =
  | { page: "home"; at?: "bloque" }
  | { page: "workspaces" }
  | { page: "workspace"; name: string }
  | { page: "bricks" }
  | { page: "brick"; namespace: string; name: string; tab: BrickTab }
  | { page: "projects"; team?: string | undefined }
  | { page: "project"; namespace: string; name: string; tab: Tab }
  | { page: "todo"; team: string }
  | { page: "graph"; view: GraphView; by: GraphBy; group?: string | undefined }
  | { page: "egoGraph"; kind: "project" | "brick" | "workspace"; namespace: string; name: string; depth: 1 | 2; view: GraphView }
  | { page: "deployments" }
  | { page: "selfService"; offer?: string | undefined }
  | { page: "me" }
  /** Out of the grammar (RFC 0015 §4.2): the « introuvable » panel. */
  | { page: "notFound" };

/** A DNS name, as the API checks it; anything else is not a project path. */
const DNS = /^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$/;
/** A team name: a DNS label that fits in `team-<name>`. */
const TEAM = /^[a-z0-9]([a-z0-9-]{0,56}[a-z0-9])?$/;

/** `"/projets/x?team=y"`, or an old `"/projets/x?team=y"`. */
export function parseRoute(address: string): Route {
  const [path = "", query = ""] = address.replace(/^#/, "").replace(/^\//, "").split("?");
  const parts = path.split("/");
  if (parts[0] === "teams" && parts.length === 3 && parts[2] === "a-faire") {
    const team = parts[1];
    if (team !== undefined && TEAM.test(team)) {
      return { page: "todo", team };
    }
  }
  if (parts[0] === "deploiements" && parts.length === 1) {
    return { page: "deployments" };
  }
  if (parts[0] === "me" && parts.length === 1) {
    return { page: "me" };
  }
  if (parts[0] === "self-service" && parts.length <= 2) {
    const offer = parts[1];
    if (offer === undefined || offer === "") {
      return { page: "selfService" };
    }
    if (/^[a-z0-9-]{1,40}$/.test(offer)) {
      return { page: "selfService", offer };
    }
  }
  if (parts[0] === "graphe") {
    const q = new URLSearchParams(query);
    const view: GraphView = q.get("vue") === "tableau" ? "table" : "graph";
    if (parts.length === 1) {
      const by: GraphBy = q.get("par") === "system" ? "system" : "team";
      // `team=` is RFC 0014's filter: a group of the overview by team.
      const group = q.get("groupe") ?? (by === "team" ? q.get("team") : null);
      return { page: "graph", view, by, ...(group !== null && group !== "" && group.length <= 253 ? { group } : {}) };
    }
    // RFC 0016: a workspace of the viewer, by its name alone.
    const ws = parts[2];
    if (parts[1] === "workspaces" && parts.length === 3 && ws !== undefined && DNS.test(ws)) {
      return { page: "egoGraph", kind: "workspace", namespace: "", name: ws, depth: q.get("profondeur") === "2" ? 2 : 1, view };
    }
    const brick = parts[1] === "briques";
    const [namespace, name] = brick ? [parts[2], parts[3]] : [parts[1], parts[2]];
    if (parts.length === (brick ? 4 : 3) && namespace !== undefined && name !== undefined && DNS.test(namespace) && DNS.test(name)) {
      return { page: "egoGraph", kind: brick ? "brick" : "project", namespace, name, depth: q.get("profondeur") === "2" ? 2 : 1, view };
    }
    return { page: "notFound" };
  }
  if (parts[0] === "ce-qui-bloque" && parts.length === 1) {
    return { page: "home", at: "bloque" };
  }
  if (parts[0] === "workspaces" && parts.length === 1) {
    return { page: "workspaces" };
  }
  if (parts[0] === "workspaces" && parts.length === 2) {
    const name = parts[1];
    if (name !== undefined && DNS.test(name)) {
      return { page: "workspace", name };
    }
  }
  if (parts[0] === "" && parts.length === 1) {
    return { page: "home" };
  }
  if (parts[0] === "briques" && parts.length >= 3 && parts.length <= 4) {
    const [, namespace, name, tab] = parts;
    if (namespace !== undefined && name !== undefined && DNS.test(namespace) && DNS.test(name) && (tab === undefined || tab === "build" || tab === "exploitation")) {
      return { page: "brick", namespace, name, tab: tab ?? "deploiement" };
    }
  }
  if (parts[0] === "briques") {
    return { page: "bricks" };
  }
  if (parts[0] !== "projets") {
    return { page: "notFound" };
  }
  const [, namespace, name, tab] = parts;
  if (namespace !== undefined && name !== undefined && parts.length <= 4) {
    const t = tab ?? "code";
    if (DNS.test(namespace) && DNS.test(name) && isTab(t)) {
      return { page: "project", namespace, name, tab: t };
    }
  }
  const team = new URLSearchParams(query).get("team");
  return team !== null && TEAM.test(team) ? { page: "projects", team } : { page: "projects" };
}

/** A plugin's tab key: the manifest's ids (a DNS label of 30, then of 63). */
const PLUGIN_TAB = /^[a-z0-9]([a-z0-9-]{0,28}[a-z0-9])?\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/;

export function isTab(t: string): t is Tab {
  return TABS.includes(t) || PLUGIN_TAB.test(t);
}

export function projectHref(namespace: string, name: string, tab: Tab = "code"): string {
  const base = `/projets/${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  return tab === "code" ? base : `${base}/${tab}`;
}

export function projectsHref(team?: string): string {
  return team === undefined ? "/projets" : `/projets?team=${encodeURIComponent(team)}`;
}

export function brickHref(namespace: string, name: string, tab: BrickTab = "deploiement"): string {
  const base = `/briques/${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  return tab === "deploiement" ? base : `${base}/${tab}`;
}

export function todoHref(team: string): string {
  return `/teams/${encodeURIComponent(team)}/a-faire`;
}

export function workspaceHref(name: string): string {
  return `/workspaces/${encodeURIComponent(name)}`;
}

export function selfServiceHref(offer?: string): string {
  return offer === undefined ? "/self-service" : `/self-service/${encodeURIComponent(offer)}`;
}

export function workspacesHref(): string {
  return "/workspaces";
}

export function deploymentsHref(): string {
  return "/deploiements";
}

export function blockingHref(): string {
  return "/ce-qui-bloque";
}

export function graphHref(view: GraphView = "graph", by: GraphBy = "team", group?: string): string {
  const q = new URLSearchParams();
  if (by === "system") {
    q.set("par", "system");
  }
  if (group !== undefined && group !== "") {
    q.set("groupe", group);
  }
  if (view === "table") {
    q.set("vue", "tableau");
  }
  const query = q.toString();
  return query === "" ? "/graphe" : `/graphe?${query}`;
}

/** The view centred on a project or a brick (RFC 0015 §4.2). */
export function egoHref(kind: "project" | "brick" | "workspace", namespace: string, name: string, depth: 1 | 2 = 1, view: GraphView = "graph"): string {
  const q = new URLSearchParams();
  if (depth === 2) {
    q.set("profondeur", "2");
  }
  if (view === "table") {
    q.set("vue", "tableau");
  }
  const base =
    kind === "workspace"
      ? `/graphe/workspaces/${encodeURIComponent(name)}`
      : `/graphe/${kind === "brick" ? "briques/" : ""}${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  const query = q.toString();
  return query === "" ? base : `${base}?${query}`;
}

/**
 * The address of a route, from the builders above: what `navigation.ts`
 * pushes, so nothing out of the grammar or of another origin ever enters the
 * history (RFC 0015 T2). `undefined` for the « introuvable » panel.
 */
export function hrefOf(r: Route): string | undefined {
  switch (r.page) {
    case "home":
      return r.at === "bloque" ? blockingHref() : "/";
    case "workspaces":
      return workspacesHref();
    case "workspace":
      return workspaceHref(r.name);
    case "bricks":
      return "/briques";
    case "brick":
      return brickHref(r.namespace, r.name, r.tab);
    case "projects":
      return projectsHref(r.team);
    case "project":
      return projectHref(r.namespace, r.name, r.tab);
    case "todo":
      return todoHref(r.team);
    case "graph":
      return graphHref(r.view, r.by, r.group);
    case "egoGraph":
      return egoHref(r.kind, r.namespace, r.name, r.depth, r.view);
    case "deployments":
      return deploymentsHref();
    case "selfService":
      return selfServiceHref(r.offer);
    case "me":
      return "/me";
    case "notFound":
      return undefined;
  }
}

/**
 * Sign in, then come back to `r` (RFC 0015 decision 2): its address, as a
 * builder gives it; the server checks it again (T8). The home page needs none.
 */
export function signInHref(r: Route): string {
  const back = hrefOf(r);
  return back === undefined || back === "/" ? "/auth/login" : `/auth/login?next=${encodeURIComponent(back)}`;
}
