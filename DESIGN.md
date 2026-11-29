---
name: Weebo-SI portail
description: The platform's catalogue and morning dashboard, on the batlehub-design baseline.
colors:
  ground: "oklch(0.07 0.018 18)"
  ground-raised: "oklch(0.155 0.022 18)"
  ground-sunk: "oklch(0.045 0.014 18)"
  ink: "oklch(0.93 0.018 25)"
  ink-dim: "oklch(0.62 0.045 30)"
  rule-soft: "oklch(0.34 0.03 25)"
  rule-strong: "oklch(0.52 0.06 25)"
  accent: "oklch(0.65 0.235 25)"
  accent-ink: "oklch(0.1 0.02 18)"
  copper: "oklch(0.72 0.14 52)"
  focus: "oklch(0.85 0.16 85)"
typography:
  section-head:
    fontFamily: "Silkscreen, monospace"
    fontSize: "24px"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "0.04em"
  group-head:
    fontFamily: "Silkscreen, monospace"
    fontSize: "16px"
    fontWeight: 400
    letterSpacing: "0.04em"
  row:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "15px"
    fontWeight: 400
  body:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.6
  meta:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "12px"
    fontWeight: 400
    letterSpacing: "0.1em"
rounded:
  none: "0"
spacing:
  s1: "4px"
  s2: "8px"
  s3: "12px"
  s4: "16px"
  s5: "24px"
  s6: "40px"
components:
  action:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    typography: "{typography.group-head}"
    rounded: "{rounded.none}"
    padding: "12px 16px"
  control:
    backgroundColor: "transparent"
    textColor: "{colors.ink-dim}"
    typography: "{typography.meta}"
    rounded: "{rounded.none}"
    padding: "8px 12px"
  control-hover:
    textColor: "{colors.ink}"
  control-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    typography: "{typography.meta}"
    rounded: "{rounded.none}"
    padding: "8px 12px"
  command-input:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.ink}"
    typography: "{typography.row}"
    rounded: "{rounded.none}"
    padding: "8px 72px 8px 12px"
  command-option-active:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.ground}"
    padding: "8px 12px"
  daily-band:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.ground}"
    typography: "{typography.row}"
    padding: "12px 24px"
  daily-band-dark:
    backgroundColor: "{colors.ground-raised}"
    textColor: "{colors.ink}"
    padding: "12px 24px"
  nav-cell-current:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.ground}"
    typography: "{typography.meta}"
    padding: "8px 12px"
  rail:
    width: "400px"
---

# Design System: Weebo-SI portail

## Overview

**Creative North Star: "The Morning Answer"**

The portal is **batlehub-design, inherited whole**. Its tokens, both renditions, the two faces, the dot grid and every Named Rule live in the house baseline (`.claude/skills/batlehub-design/DESIGN.md`, tokens vendored into `ui/src/styles/tokens.css` at upstream 2336695). This file does not restate them. The baseline governs anything not written here; where this file decides something, the portal follows this file. The frontmatter mirrors the vendored dark rendition, which is the default, so the tooling has something to render. Refresh the values from the skill, never by editing them here. The light rendition's values are in the sidecar.

What the portal adds is one composition idea: the first screen answers "what blocks me today" before it shows any inventory. One triaged queue owns the left column. A narrow rail holds what you own and a small daily ritual. A command field sits always at hand in the header. The page title never takes the first viewport. The one extension to the material is a single strip of ink (or of raised ground) carrying the admin's message of the day.

**Key Characteristics:**
- Baseline tokens, faces, zero radius and Named Rules, inherited by reference.
- The home is a queue with a 400px rail, split by a dashed vertical rule.
- State is pattern, word and hue together. À faire is crimson, à surveiller is copper.
- Exactly one filled action per view.
- Icons are figures on the 16px dot grid, never glyphs.

## Colors

The palette is the baseline's, with no portal colour added. The portal only decides which job each hue does on its surfaces.

### Primary
- **Crimson** (`accent`): the filled action, links, and **à faire** in the triage queue. Painting à faire crimson is the baseline's `blocked` job, one of crimson's four jobs under the One Synthetic Rule. It is not a fifth job.

### Secondary
- **Copper** (`copper`): **à surveiller** in the queue, and the stale-data strip (a copper rule above and below).

### Neutral
- **Ink / dim ink / rules / grounds**: exactly as the baseline assigns them. The only portal-specific use is the « Du jour » band, which takes ink as a ground in the light rendition and `ground-raised` in the dark one (see Components).

### Named Rules
**The Queue Hue Rule.** In a triage row, à faire is always crimson on the coarse 2×2 matrix (three of four cells lit) and à surveiller is always copper on the fine 3×3 matrix (eight of nine lit), with the word written beside it. A queue row never carries a hue without its matrix and its word.

## Typography

**Display Font:** Silkscreen (monospace fallback), at 16 and 24px only
**Body Font:** JetBrains Mono (ui-monospace fallback)

**Character:** Inherited unchanged. Silkscreen heads the sections and JetBrains Mono carries everything that is read.

### Hierarchy
- **Section head** (Silkscreen 700, 24px, line-height 1): the queue's h2 « Ce qui bloque », the brand, and the H1 where one is visible.
- **Group head** (Silkscreen 400, 16px): the queue's h3 groups, the rail's h2 « Mes workspaces », and the band's « Du jour » label. The count sits at the right edge in JetBrains Mono 15px, dim ink.
- **Row** (400, 15px): names, the queue's "thing" and its phrase, command-bar labels, the band message.
- **Body** (400, 13px, line-height 1.6): default text.
- **Meta** (400, 12px, 0.1em, uppercase): state words, summaries, the band's author, nav cells, controls, the result kind.

### Named Rules
**The No-Poster H1 Rule.** Every page has one H1. On the home page and on the subject pages (project, brick, workspace) it is visually hidden, because the subject's own card or the queue is the first thing worth seeing. Where it is shown, it is a 24px section head, never the baseline's 56–72px display step. No portal page opens on a title poster.

## Layout

- **Header** (one row, wraps): brand, the segmented nav (Accueil, Projets, Briques), the command field taking the free width (grows from 320px up to 560px), then the user and sign-out pushed right. A dashed soft rule sits under it.
- **« Du jour » band**: full width, directly under the header, only when there is a message. It stacks message and author under 900px.
- **Home grid**: the queue gets `minmax(0, 1fr)` and the rail gets `minmax(280px, 400px)`. The queue column carries 40px of right padding and a **dashed vertical rule** (`rule-soft`), and the rail has 24px of left padding. **At 1024px and below** the grid becomes one column: the rule is dropped and the rail follows the queue, 24px below it.
- **Queue row**: a three-column grid (9.5rem state | thing | gesture), 16px gap, baseline-aligned, 12px vertical padding. **At 720px and below** it becomes a single column, with the gesture left-aligned.
- Spacing is the baseline's s1–s6 scale, with no other value. Page padding is 24px (16px under 900px).

### Named Rules
**The Queue-First Rule.** On the home page the left column is the triaged answer and nothing else. Inventory (my workspaces) and the ritual (the meme) live in the rail, and the rail never comes before the queue in source order or on a narrow screen.

## Elevation & Depth

Flat, as in the baseline (Flat-At-Rest Rule). The portal adds no shadow. The only box-shadows are the baseline's hard rings on hover of a filled action (`.action`, `.ctl.primary`). The command bar's listbox floats with a 1px ink border and no shadow.

## Shapes

Zero radius everywhere (inherited). Hairlines are dashed `rule-soft` between rows and at rest, and solid `rule-strong` under group heads and around interactive boundaries. The home's column split is the one vertical hairline in the system.

## Components

### Buttons
- **Filled action** (`.action`, `.ctl.primary`): crimson with counter-ink, in Silkscreen (`.action`) or tracked mono (`.ctl.primary`).
- **Control** (`.ctl`): transparent, with a `rule-strong` border and 12px uppercase mono in dim ink. Ink text and an `ink-dim` border on hover.

**The One Filled Action Rule.** A view carries exactly one crimson fill. On the home page it is the start of the **first failed workspace** in the queue. Every other gesture is a control, including the other workspaces' starts. If no workspace has failed, the home page has no fill.

### Inputs / Fields: the command bar « Aller à… »
- **Style:** ground fill, a 1px `rule-strong` border, zero radius, 15px row text and a crimson caret. A `Ctrl K` key cap sits inside the right edge (hidden under 720px).
- **Focus:** a 2px amber `focus` outline at offset 0, with the border going to ink. Hover moves the border to dim ink.
- **Behaviour:** an ARIA 1.2 combobox. It filters every project, workspace and brick the viewer can read, in place, and shows at most 8 options. The listbox hangs 1px under the field with an ink border and dashed separators. The active option is inverted (ink ground, ground text). Each option shows label | dim detail | uppercase kind. Escape clears and closes but keeps focus. Results are announced through a hidden status.
- **Shortcut:** **Ctrl K (Cmd K) only.** No single-key shortcut, ever (RGAA 12.10).

### Navigation
- A segmented strip inside a `rule-strong` border. Cells use 12px uppercase tracked mono in dim ink. The current cell is inverted (ink ground, ground text, 700).

### « Du jour » band (signature)
- One strip under the header, the only place the portal uses a pole colour as a ground. The layout is the Silkscreen 16px label « Du jour », then the message (15px, max 110ch), then the author at the right edge (meta).
- **Light rendition:** ink ground with paper text.
- **Dark rendition:** `ground-raised` with ink text and a solid `rule-strong` rule beneath. On near-black the ink pole is the brightest thing on the page and would outshout the queue. The rule carries the boundary, because raised ground alone is an undependable fill.
- It is absent when there is no message, and it never shows a time (the message is static config).

### Triage queue (signature)
- **h2** « Ce qui bloque » (section head) with a **one-line summary** on the same baseline at the right: « n à faire · n à surveiller », or the all-clear line.
- **h3 groups** (group head + count, solid rule under): Workspaces, CI en échec, Contrôles sur mes projets. Each group sorts à faire before à surveiller. An empty group says so in one dim line.
- **Row grammar:** the state matrix and its word | the thing (a linked name, then the phrase, with any detail on a new 12px dim line) | **one gesture at the right edge** (a control with a dot-grid "out" icon). A workspace's « Vérifier le clone » sits under its text, full width, because its log needs the room. A check row's gesture is its project link, which opens the tab that fixes it.

### Workspaces rail
- The h2 « Mes workspaces » with its count. One line per workspace: the name above its state and approximate volume, with an open/start control at the right. This is the inventory. Anything that needs a gesture is already in the queue.

### Meme of the day
- A group head, then a figure in a `rule-strong` frame with the image on `ground-raised` (`object-fit: contain`, max 320px tall, 400×240 intrinsic). The caption carries the author and a « Suivant » control with the "next" dot icon, behind a dashed rule. « Suivant » only appears when there is more than one meme.
- **Images are same-origin only** (the CSP allows no other) and **alt is required** (the server refuses an empty one). **No animated images**: GIF is refused at startup and animated WebP must not be used, since an animation would have no pause control. When the user clicks « Suivant », the new alt is announced politely. Everyone sees the same meme on the same day.

### DotIcon
- Every icon is an inline SVG figure on a **16px viewBox of 2px filled cells**, drawn at 14px in `currentColor` with crisp edges, decorative (`aria-hidden`; the control carries the name). The current figures are "out" (↗), "next" (→) and "lock". This applies the baseline's "the dot grid is the icon system". Its figures are cells, not the baseline's 1.5px strokes, so they match the wordmark and the state matrices. It replaces every glyph icon in the portal.

### Named Rules
**The No-Glyph Icon Rule.** An arrow, lock or tick is a DotIcon figure, never a Unicode character or an icon font. A new icon is a new cell list on the 16px grid.

## Do's and Don'ts

### Do:
- **Do** inherit every token, face and Named Rule from batlehub-design. Write here only what the portal changes or adds.
- **Do** give each home queue row its state matrix and word, the thing, its detail and exactly one gesture at the right edge.
- **Do** keep one crimson fill per view. On the home page it is the first failed workspace's start.
- **Do** split the home page into queue | 400px rail on a dashed vertical rule, collapsing to one column at 1024px and below.
- **Do** carry the « Du jour » band on ink in light and on raised ground with a solid rule in dark.
- **Do** open the command bar with Ctrl K only.

### Don't:
- **Don't** show a page H1 as a poster. Hide it on home and on subject pages, and keep any visible one at 24px.
- **Don't** add a single-key keyboard shortcut.
- **Don't** use a glyph or an icon font as an icon. Use DotIcon.
- **Don't** serve a meme from another origin, without alt text, or animated.
- **Don't** add a hue for a fifth condition. À faire is crimson (`blocked`) and à surveiller is copper.
