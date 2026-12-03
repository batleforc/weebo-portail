// The theme preference (batlehub-design « Stored Preference »): stored as
// system|light|dark, never as what it resolves to; resolved on <html
// data-theme>. public/theme.js does the same before first paint.

export type ThemePref = "system" | "light" | "dark";

const KEY = "weebo-portail.theme";
export const LIGHT = "(prefers-color-scheme: light)";

export function storedTheme(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    return v === "light" || v === "dark" ? v : "system";
  } catch {
    return "system";
  }
}

export function systemTheme(): "light" | "dark" {
  return matchMedia(LIGHT).matches ? "light" : "dark";
}

/** Stores `pref` (session only when storage is refused) and applies it. */
export function setTheme(pref: ThemePref): void {
  try {
    localStorage.setItem(KEY, pref);
  } catch {
    /* private mode: this session only */
  }
  applyTheme(pref);
}

export function applyTheme(pref: ThemePref): void {
  document.documentElement.dataset.theme = pref === "system" ? systemTheme() : pref;
}
