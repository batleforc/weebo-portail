// Moving between pages without reloading (RFC 0015 §5.2). The only module
// that writes the history: what it pushes is always the address a builder of
// `route.ts` gives for a route `parseRoute` recognised, so an address out of
// the grammar or of another origin never enters it (threat T2).
import { hrefOf, parseRoute } from "./route";

/** Goes to `href` (an address of `route.ts`), then tells the page. */
export function navigate(href: string, replace = false): void {
  const r = parseRoute(href);
  const to = hrefOf(r);
  if (to === undefined) {
    return;
  }
  if (replace) {
    window.history.replaceState(null, "", to);
  } else if (to !== window.location.pathname + window.location.search) {
    window.history.pushState(null, "", to);
  }
  // The same address clicked again still tells the page: it moves the focus.
  window.dispatchEvent(new PopStateEvent("popstate"));
}

/**
 * An old `#/…` address (RFC 0014 and before) becomes its path, without a
 * request; a fragment that is not an address (`#main`) is left alone, and
 * one out of the grammar too: the page then says « introuvable ».
 */
export function rewriteLegacyHash(): void {
  const hash = window.location.hash;
  if (!hash.startsWith("#/")) {
    return;
  }
  const to = hrefOf(parseRoute(hash));
  if (to === undefined) {
    return;
  }
  // `/?selfservice=ok#/self-service/x` (a redirect of an older portal): the
  // page's query goes with it when the fragment has none of its own.
  const search = window.location.search;
  window.history.replaceState(null, "", to.includes("?") || search === "" ? to : `${to}${search}`);
}

/** Where the page is: the path and query, or an old fragment that could not be rewritten. */
export function currentAddress(): string {
  return window.location.hash.startsWith("#/") ? window.location.hash : window.location.pathname + window.location.search;
}

/**
 * A click on a link of this origin whose address `route.ts` recognises is a
 * move inside the page. Anything else is the browser's: another origin,
 * `/auth/…`, `/api/…`, a modifier key or the middle button (a new tab), a
 * `target`, a `download`.
 */
function onClick(event: MouseEvent): void {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
    return;
  }
  const a = event.target instanceof Element ? event.target.closest("a") : null;
  // An SVG link's `href` is not a string: the attribute is read instead.
  const raw = a?.getAttribute("href");
  if (a === null || raw === null || raw === undefined || a.hasAttribute("download") || (a.getAttribute("target") ?? "_self") !== "_self") {
    return;
  }
  const url = new URL(raw, window.location.href);
  if (url.origin !== window.location.origin || url.pathname === window.location.pathname && url.search === window.location.search && url.hash !== "") {
    return;
  }
  if (hrefOf(parseRoute(url.pathname + url.search)) === undefined) {
    return;
  }
  event.preventDefault();
  navigate(url.pathname + url.search);
}

/** Listens to the clicks of the whole document; gives back how to stop. */
export function interceptLinks(): () => void {
  document.addEventListener("click", onClick);
  return () => {
    document.removeEventListener("click", onClick);
  };
}
