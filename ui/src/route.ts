// Hash routes: the server serves files only, so the page reads its place
// from `location.hash` (no history fallback to configure).
//   (none), #/briques            → the bricks
//   #/projets                    → the projects
//   #/projets/<namespace>/<name> → one project

export type Route =
  | { page: "bricks" }
  | { page: "projects" }
  | { page: "project"; namespace: string; name: string };

/** A DNS name, as the API checks it; anything else is not a project path. */
const DNS = /^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$/;

export function parseRoute(hash: string): Route {
  const parts = hash.replace(/^#\/?/, "").split("/");
  if (parts[0] !== "projets") {
    return { page: "bricks" };
  }
  const [, namespace, name] = parts;
  if (namespace !== undefined && name !== undefined && parts.length === 3) {
    if (DNS.test(namespace) && DNS.test(name)) {
      return { page: "project", namespace, name };
    }
  }
  return { page: "projects" };
}

export function projectHref(namespace: string, name: string): string {
  return `#/projets/${encodeURIComponent(namespace)}/${encodeURIComponent(name)}`;
}
