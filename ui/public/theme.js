// Resolves the theme before first paint (batlehub-design « Stored
// Preference »): the stored preference is system|light|dark, the resolved
// value goes on <html data-theme>. A file, not an inline script: the
// portal's CSP is `script-src 'self'`. Same key as src/theme.ts.
(function () {
  var pref = "system";
  try {
    pref = localStorage.getItem("weebo-portail.theme") || "system";
  } catch (e) {
    /* private mode: the system answer */
  }
  if (pref !== "light" && pref !== "dark") {
    pref = matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  document.documentElement.dataset.theme = pref;
})();
