// Hash routes: the server serves files only, so the page reads its place
// from `location.hash` (no history fallback to configure).
//   (none)                                    → home: the dashboard if on, else the bricks
//   #/briques                                 → the bricks
//   #/workspaces/<name>                       → one of my workspaces
//   #/projets                                 → the projects
//   #/projets/<namespace>/<name>[/deploiement] → one project, its tab
//   #/teams/<team>/a-faire                    → what a team has to do

export type Tab = "code" | "deploiement";

export type Route =
  | { page: "home" }
  | { page: "workspace"; name: string }
  | { page: "bricks" }
  | { page: "projects" }
  | { page: "project"; namespace: string; name: string; tab: Tab }
  | { page: "todo"; team: string };

/** A DNS name, as the API checks it; anything else is not a project path. */
const DNS = /^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$/;
/** A team name: a DNS label that fits in `team-<name>`. */
const TEAM = /^[a-z0-9]([a-z0-9-]{0,56}[a-z0-9])?$/;

export function parseRoute(hash: string): Route {
  const parts = hash.replace(/^#\/?/, "").split("/");
  if (parts[0] === "teams" && parts.length === 3 && parts[2] === "a-faire") {
    const team = parts[1];
    if (team !== undefined && TEAM.test(team)) {
      return { page: "todo", team };
    }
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
  if (parts[0] !== "projets") {
    return { page: "bricks" };
  }
  const [, namespace, name, tab] = parts;
  const known = tab === undefined || tab === "code" || tab === "deploiement";
  if (namespace !== undefined && name !== undefined && parts.length <= 4 && known) {
    if (DNS.test(namespace) && DNS.test(name)) {
      return { page: "project", namespace, name, tab: tab ?? "code" };
    }
  }
  return { page: "projects" };
}

export function projectHref(namespace: string, name: string, tab: Tab = "code"): string {
  const base = `#/projets/${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
  return tab === "code" ? base : `${base}/${tab}`;
}

export function todoHref(team: string): string {
  return `#/teams/${encodeURIComponent(team)}/a-faire`;
}

export function workspaceHref(name: string): string {
  return `#/workspaces/${encodeURIComponent(name)}`;
}
