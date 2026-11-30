// Hash routes: the server serves files only, so the page reads its place
// from `location.hash` (no history fallback to configure).
//   (none)                                    → home: « Mon périmètre » if the dashboard is on, else the bricks
//   #/ce-qui-bloque                           → home, at « Ce qui bloque » (RFC 0013)
//   #/briques                                 → the bricks
//   #/workspaces                              → my workspaces, a facet of the catalogue (RFC 0013)
//   #/workspaces/<name>                       → one of my workspaces
//   #/projets[?team=<team>]                   → the projects, those of one team (RFC 0013)
//   #/projets/<namespace>/<name>[/<tab>]      → one project, its tab
//   #/briques/<namespace>/<name>[/build|/exploitation] → one brick, its tab
//   #/graphe[?par=system][&groupe=<g>][&vue=tableau] → the overview, one node per team or system (RFC 0015)
//   #/graphe/<namespace>/<name>[?profondeur=2][&vue=tableau] → centred on a project
//   #/graphe/briques/<namespace>/<name>[…]     → centred on a brick
//   #/teams/<team>/a-faire                    → what a team has to do
//   #/self-service[/<offer>]                  → the offers, one offer's form (RFC 0010)
//   #/me                                      → my account: the token and the apiserver's view of it

/** In the order of RFC 0008 §4.5: Code, Build, Interfaces, Déploiement, Exploitation. */
export type Tab = "code" | "build" | "interfaces" | "deploiement" | "exploitation";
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
  | { page: "egoGraph"; kind: "project" | "brick"; namespace: string; name: string; depth: 1 | 2; view: GraphView }
  | { page: "selfService"; offer?: string | undefined }
  | { page: "me" };

/** A DNS name, as the API checks it; anything else is not a project path. */
const DNS = /^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$/;
/** A team name: a DNS label that fits in `team-<name>`. */
const TEAM = /^[a-z0-9]([a-z0-9-]{0,56}[a-z0-9])?$/;

export function parseRoute(hash: string): Route {
  const [path = "", query = ""] = hash.replace(/^#\/?/, "").split("?");
  const parts = path.split("/");
  if (parts[0] === "teams" && parts.length === 3 && parts[2] === "a-faire") {
    const team = parts[1];
    if (team !== undefined && TEAM.test(team)) {
      return { page: "todo", team };
    }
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
    const brick = parts[1] === "briques";
    const [namespace, name] = brick ? [parts[2], parts[3]] : [parts[1], parts[2]];
    if (parts.length === (brick ? 4 : 3) && namespace !== undefined && name !== undefined && DNS.test(namespace) && DNS.test(name)) {
      return { page: "egoGraph", kind: brick ? "brick" : "project", namespace, name, depth: q.get("profondeur") === "2" ? 2 : 1, view };
    }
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
  if (parts[0] !== "projets") {
    return { page: "bricks" };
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

function isTab(t: string): t is Tab {
  return TABS.includes(t);
}

export function projectHref(namespace: string, name: string, tab: Tab = "code"): string {
  const base = `#/projets/${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  return tab === "code" ? base : `${base}/${tab}`;
}

export function projectsHref(team?: string): string {
  return team === undefined ? "#/projets" : `#/projets?team=${encodeURIComponent(team)}`;
}

export function brickHref(namespace: string, name: string, tab: BrickTab = "deploiement"): string {
  const base = `#/briques/${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  return tab === "deploiement" ? base : `${base}/${tab}`;
}

export function todoHref(team: string): string {
  return `#/teams/${encodeURIComponent(team)}/a-faire`;
}

export function workspaceHref(name: string): string {
  return `#/workspaces/${encodeURIComponent(name)}`;
}

export function selfServiceHref(offer?: string): string {
  return offer === undefined ? "#/self-service" : `#/self-service/${encodeURIComponent(offer)}`;
}

export function workspacesHref(): string {
  return "#/workspaces";
}

export function blockingHref(): string {
  return "#/ce-qui-bloque";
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
  return query === "" ? "#/graphe" : `#/graphe?${query}`;
}

/** The view centred on a project or a brick (RFC 0015 §4.2). */
export function egoHref(kind: "project" | "brick", namespace: string, name: string, depth: 1 | 2 = 1, view: GraphView = "graph"): string {
  const q = new URLSearchParams();
  if (depth === 2) {
    q.set("profondeur", "2");
  }
  if (view === "table") {
    q.set("vue", "tableau");
  }
  const base = `#/graphe/${kind === "brick" ? "briques/" : ""}${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  const query = q.toString();
  return query === "" ? base : `${base}?${query}`;
}
