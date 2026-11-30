import { afterEach, beforeEach, expect, test } from "vitest";
import { currentAddress, interceptLinks, navigate, rewriteLegacyHash } from "./navigation";

let stop: () => void;
let moves = 0;
const count = (): void => {
  moves += 1;
};

beforeEach(() => {
  window.history.replaceState(null, "", "/");
  moves = 0;
  window.addEventListener("popstate", count);
  stop = interceptLinks();
});
afterEach(() => {
  window.removeEventListener("popstate", count);
  stop();
  document.body.innerHTML = "";
});

test("an old #/ address becomes its path, the page's query kept, without leaving the page", () => {
  window.history.replaceState(null, "", "/#/projets/team-weebo/weebodevimage/deploiement");
  rewriteLegacyHash();
  expect(window.location.pathname + window.location.search + window.location.hash).toBe("/projets/team-weebo/weebodevimage/deploiement");
  // An older portal's self-service return: its outcome survives.
  window.history.replaceState(null, "", "/?selfservice=ok&pr=12#/self-service/component");
  rewriteLegacyHash();
  expect(currentAddress()).toBe("/self-service/component?selfservice=ok&pr=12");
  // The skip link's fragment is no address: left alone.
  window.history.replaceState(null, "", "/briques#main");
  rewriteLegacyHash();
  expect(window.location.hash).toBe("#main");
});

test("legacy_hash_never_leaves_the_origin (T2): a fabricated fragment is « introuvable », never pushed", () => {
  for (const evil of ["/#//evil.example/x", "/#/\\evil.example", "/#/https://evil.example", "/#/javascript:alert(1)"]) {
    window.history.replaceState(null, "", evil);
    rewriteLegacyHash();
    expect(window.location.origin).toBe("http://localhost:3000");
    expect(window.location.hash, evil).not.toBe("");
  }
  const before = window.history.length;
  navigate("//evil.example/x");
  navigate("https://evil.example/projets");
  expect(window.history.length).toBe(before);
  expect(moves).toBe(0);
});

function link(href: string, attrs: Record<string, string> = {}): HTMLAnchorElement {
  const a = document.createElement("a");
  a.setAttribute("href", href);
  for (const [k, v] of Object.entries(attrs)) {
    a.setAttribute(k, v);
  }
  document.body.append(a);
  return a;
}

/** Whether the page took the click; jsdom would otherwise follow the link, so it is then cancelled. */
function click(a: Element, init: MouseEventInit = {}): boolean {
  let taken = false;
  const after = (e: Event): void => {
    taken = e.defaultPrevented;
    e.preventDefault();
  };
  window.addEventListener("click", after);
  a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ...init }));
  window.removeEventListener("click", after);
  return taken;
}

test("an internal link moves inside the page; Back comes back by popstate", () => {
  expect(click(link("/projets/team-weebo/weebodevimage"))).toBe(true);
  expect(window.location.pathname).toBe("/projets/team-weebo/weebodevimage");
  expect(moves).toBe(1);
  // A link of the drawing is an SVG link: its href is read as an attribute.
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const a = document.createElementNS("http://www.w3.org/2000/svg", "a");
  a.setAttribute("href", "/graphe/team-weebo/weebodevimage");
  const text = document.createElementNS("http://www.w3.org/2000/svg", "text");
  a.append(text);
  svg.append(a);
  document.body.append(svg);
  expect(click(text)).toBe(true);
  expect(window.location.pathname).toBe("/graphe/team-weebo/weebodevimage");
});

test("foreign_links_are_left_to_the_browser (T2): another origin, /auth, /api, a new tab, a download", () => {
  for (const href of ["https://evil.example/projets", "//evil.example/projets", "/auth/login", "/api/v1/me", "/scalar", "#main", "mailto:x@y"]) {
    expect(click(link(href)), href).toBe(false);
  }
  expect(click(link("/projets", { target: "_blank" }))).toBe(false);
  expect(click(link("/projets", { download: "" }))).toBe(false);
  expect(click(link("/projets"), { ctrlKey: true })).toBe(false);
  expect(click(link("/projets"), { button: 1 })).toBe(false);
  expect(moves).toBe(0);
  expect(window.location.pathname).toBe("/");
});
