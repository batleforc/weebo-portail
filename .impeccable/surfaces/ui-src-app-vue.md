---
version: 1
slug: "ui-src-app-vue"
primary_target: "ui/src/App.vue"
related_targets: ["ui/src/components/HomeQueue.vue","ui/src/components/WorkspacesRail.vue"]
---

# Surface brief — Accueil et coque du portail

Scope: the app shell (header, navigation, page heads) and the Accueil. Mode: Operate.
Audience: developers, ops and the platform admin, every morning. Job: know
what blocks me, then jump to the tool that fixes it.

## Direction contract

THESIS: The morning answer comes first: one triaged queue of what blocks me,
with a command bar always at hand. Refuses the category default of a page
title the size of a poster above a stack of equal sections.

OWN-WORLD: batlehub-design untouched (paper ground, ink, crimson for
action and à faire, copper for à surveiller, Silkscreen at 16/24 only for
section heads, JetBrains Mono for everything read, dashed hairlines at
rest, solid under state, resolution dots as state). Portal extension: one
ink band (the « Du jour » strip, raised ground with a rule in the dark
rendition, where the ink pole would outshout the queue) and a two-column work area split by a
dashed vertical rule.

STORY: The user lands, reads today's message, sees the blocked count,
acts on the first row (start, check the clone, open the CI), glances at
their workspaces and the meme, leaves for Che.

FIRST VIEWPORT: Header 56px: brand, nav (Accueil, Projets, Briques), the
« Aller à… » command field (Ctrl K) taking the free width, user and sign
out. Under it the ink « Du jour » band (message and its author; static config, so no time). Main grid:
left 1fr, « Ce qui bloque » with its one-line summary (n à faire · n à
surveiller: the morning answer before any row, and the h2 the queue needs),
then three groups (Workspaces, CI en échec, Contrôles sur mes projets;
« Workspaces », not « bloqués », because the group also holds à surveiller),
each head with its count, rows with state
dots + word, the thing, the detail, one action at the right edge (a
workspace's « Vérifier le clone » sits under its text, because its log
needs the row's width; a check row's gesture is its project link, which
opens the tab that fixes it); the first failed workspace's start is the
view's one filled action; right
400px rail, Mes workspaces (name, state, open/start) then the meme of the
day framed with alt text, author and « Suivant ». No page H1 poster.
Signature move: the command field filters every project, workspace and
brick in place, keyboard first.

FORM: Command-first « Bande du jour », 2nd on the reroll list; seed:88fbdc48f54d3fc6

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
