// Two synthetic memes for `task ui:stub`, drawn as SVG on an 8px grid so they
// sit in the batlehub world. Served by the stub middleware only.
const frame = (body: string): string =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 240" shape-rendering="crispEdges"><rect width="400" height="240" fill="#2a1a1b"/>${body}</svg>`;
const caption = (y: number, text: string): string =>
  `<text x="200" y="${String(y)}" fill="#f8f2f2" font-family="monospace" font-weight="700" font-size="22" text-anchor="middle" letter-spacing="1">${text}</text>`;

export const memeSvgs: Record<string, string> = {
  "meme-ci.svg": frame(
    caption(40, "QUAND LA CI PASSE") +
      // a deadpan pixel face
      `<g fill="#f8f2f2"><rect x="152" y="72" width="96" height="8"/><rect x="144" y="80" width="8" height="88"/><rect x="248" y="80" width="8" height="88"/><rect x="152" y="168" width="96" height="8"/><rect x="168" y="104" width="16" height="16"/><rect x="216" y="104" width="16" height="16"/><rect x="176" y="144" width="48" height="8"/></g>` +
      caption(216, "DU PREMIER COUP"),
  ),
  "meme-friday.svg": frame(
    caption(40, "DÉPLOYER UN VENDREDI") +
      // a server rack and its flames
      `<g fill="#f8f2f2"><rect x="168" y="96" width="64" height="88"/></g><g fill="#2a1a1b"><rect x="176" y="112" width="48" height="8"/><rect x="176" y="136" width="48" height="8"/><rect x="176" y="160" width="48" height="8"/></g><g fill="#d9534f"><rect x="160" y="80" width="16" height="16"/><rect x="200" y="64" width="16" height="32"/><rect x="224" y="80" width="16" height="16"/></g><g fill="#e0a040"><rect x="184" y="72" width="8" height="24"/><rect x="208" y="56" width="8" height="16"/></g>` +
      caption(216, "À 17 H"),
  ),
};
