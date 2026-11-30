<script setup lang="ts">
// The Graphe overview (RFC 0015 §4.2): one node per team or system, the
// bricks they touch, and links that count the relations they sum up; its
// size follows the number of groups, never the number of projects. A group
// opens its Tableau view, a brick its centred view. The Tableau view is the
// complete representation (RGAA). Names are text, never markup (T7); every
// href comes from a listed project or brick, or from `route.ts`.
import { computed } from "vue";
import type { Brick, ProjectSummary, WorkspaceList } from "../client";
import { type GroupNode, WORKSPACES_GROUP, overview, declarerLabel, relationWord, rowsOf, stateWord, touchesGroup } from "../graph";
import { layout } from "../layout";
import { messages } from "../messages";
import { resolve } from "../relations";
import { navigate } from "../navigation";
import { type GraphBy, type GraphView, graphHref } from "../route";
import RelationsTable from "./RelationsTable.vue";

const props = defineProps<{
  projects: readonly ProjectSummary[];
  bricks: readonly Brick[];
  /** The list of projects held more than one page: the graph is partial. */
  truncated: boolean;
  bricksUnread: boolean;
  view: GraphView;
  by: GraphBy;
  /** The Tableau view of one group. */
  group?: string | undefined;
  /** RFC 0016: the viewer's workspaces, when the dashboard is on. */
  workspaces?: WorkspaceList | undefined;
}>();
const t = messages.graph;

const edges = computed(() => resolve(props.projects, props.bricks, props.workspaces));
const ov = computed(() => overview(props.projects, edges.value, props.by));
const groups = computed(() => ov.value.nodes.filter((n) => n.nature === "group").length);
const rows = computed(() => {
  const g = props.group;
  return rowsOf(edges.value, g === undefined ? undefined : (e) => touchesGroup(e, props.by, g));
});
const unresolved = computed(() => edges.value.filter((e) => e.target.kind === "unresolved"));

function label(n: GroupNode): string {
  return n.nature === "group" && n.label === "" ? t.noGroup[props.by] : n.label;
}

function detail(n: GroupNode): string {
  if (n.word !== undefined) {
    return n.word;
  }
  return n.nature === "group" ? `${t.groupDetail(n.projects, n.internal)} · ${t.groupAction(n.action)}` : `${t.nature[n.nature]} · ${stateWord(n)}`;
}

// The drawing: groups and bricks in ranks (`layout.ts`), fixed boxes.
const W = 220;
const H = 56;
const GAP_X = 120;
const GAP_Y = 32;
const PAD = 24;

const picture = computed(() => {
  const o = ov.value;
  const placed = layout(
    o.nodes.length,
    o.links.map((l) => ({ from: l.from, to: l.to })),
  );
  const x = (i: number): number => PAD + (placed.rank[i] ?? 0) * (W + GAP_X);
  const y = (i: number): number => PAD + (placed.order[i] ?? 0) * (H + GAP_Y);
  const rowCount = placed.order.reduce((m, r) => Math.max(m, r + 1), 0);
  const kept = o.links.filter((l) => l.from !== l.to);
  return {
    width: PAD * 2 + placed.ranks * W + Math.max(0, placed.ranks - 1) * GAP_X,
    height: PAD * 2 + rowCount * H + Math.max(0, rowCount - 1) * GAP_Y,
    // Tab order follows the ranks, then the rows.
    nodes: o.nodes
      .map((n, i) => ({ n, x: x(i), y: y(i), rank: placed.rank[i] ?? 0, order: placed.order[i] ?? 0 }))
      .sort((a, b) => a.rank - b.rank || a.order - b.order),
    links: placed.edges.map((e, k) => {
      const link = kept[k];
      const [a, b] = e.reversed ? [e.to, e.from] : [e.from, e.to];
      const x1 = x(a) + W;
      const y1 = y(a) + H / 2;
      const x2 = x(b);
      const y2 = y(b) + H / 2;
      return { d: `M${String(x1)},${String(y1)} L${String(x2)},${String(y2)}`, known: link?.declared !== true, reversed: e.reversed, count: link?.count ?? 0, lx: (x1 + x2) / 2, ly: (y1 + y2) / 2 - 6 };
    }),
  };
});

function go(view: GraphView, by: GraphBy = props.by): void {
  navigate(graphHref(view, by, view === "table" ? props.group : undefined));
}

function pickBy(event: Event): void {
  go(props.view, event.target instanceof HTMLSelectElement && event.target.value === "system" ? "system" : "team");
}
</script>

<template>
  <div class="bar">
    <div
      class="seg"
      role="group"
      :aria-label="t.viewGroup"
    >
      <button
        v-for="v in (['graph', 'table'] as const)"
        :key="v"
        type="button"
        :aria-pressed="view === v"
        @click="go(v)"
      >
        {{ t.views[v] }}
      </button>
    </div>
    <label class="pick">
      <span class="meta">{{ t.by }}</span>
      <select
        :value="by"
        @change="pickBy"
      >
        <option
          v-for="b in (['team', 'system'] as const)"
          :key="b"
          :value="b"
        >{{ t.byOptions[b] }}</option>
      </select>
    </label>
  </div>

  <!-- Said again on a change of grouping, the drawing being silent (RGAA 7.5). -->
  <p
    class="meta"
    role="status"
  >
    {{ t.overviewSummary(groups, ov.nodes.length - groups, ov.relations, ov.unresolved) }}
  </p>
  <p
    v-if="truncated"
    class="meta warn"
  >
    {{ messages.projects.truncated }} {{ t.partial }}
  </p>
  <p
    v-if="bricksUnread"
    class="meta warn"
  >
    {{ t.bricksUnread }}
  </p>

  <div
    v-if="edges.length === 0"
    class="panel"
  >
    <p>{{ t.empty }}</p>
    <p>{{ t.emptyHint }}</p>
  </div>

  <template v-else-if="view === 'graph'">
    <div class="graph">
      <svg
        :viewBox="`0 0 ${picture.width} ${picture.height}`"
        :width="picture.width"
        :height="picture.height"
        role="group"
        aria-labelledby="graph-title"
      >
        <title id="graph-title">{{ t.svgTitle }}</title>
        <defs>
          <marker
            id="arrow"
            viewBox="0 0 8 8"
            refX="8"
            refY="4"
            markerWidth="8"
            markerHeight="8"
            orient="auto-start-reverse"
          >
            <path
              d="M0,0 L8,4 L0,8 z"
              class="tip"
            />
          </marker>
        </defs>
        <!-- The table says every relation in words: the strokes are decoration to a screen reader. -->
        <g aria-hidden="true">
          <template
            v-for="(l, k) in picture.links"
            :key="k"
          >
            <path
              class="e"
              :class="{ known: l.known }"
              :d="l.d"
              :marker-end="l.reversed ? undefined : 'url(#arrow)'"
              :marker-start="l.reversed ? 'url(#arrow)' : undefined"
            />
            <text
              class="lbl count"
              :x="l.lx"
              :y="l.ly"
              text-anchor="middle"
            >{{ l.count }}</text>
          </template>
        </g>
        <a
          v-for="p in picture.nodes"
          :key="p.n.key"
          class="n"
          :class="[p.n.nature, p.n.state]"
          :href="p.n.href"
          :role="p.n.href ? undefined : 'img'"
          :aria-label="t.nodeLabel(label(p.n), t.nature[p.n.nature], detail(p.n), p.n.href ? (p.n.key === WORKSPACES_GROUP ? t.openWorkspaces : p.n.nature === 'group' ? t.openTable : t.recentre) : undefined)"
        >
          <rect
            :x="p.x"
            :y="p.y"
            :width="W"
            :height="H"
          />
          <text
            :x="p.x + 12"
            :y="p.y + 20"
          >{{ label(p.n).length > 26 ? `${label(p.n).slice(0, 25)}…` : label(p.n) }}</text>
          <text
            class="lbl"
            :x="p.x + 12"
            :y="p.y + 40"
          >{{ detail(p.n) }}</text>
        </a>
      </svg>
    </div>
    <template v-if="unresolved.length > 0">
      <p class="meta">
        {{ t.unresolvedTitle(unresolved.length) }}
      </p>
      <ul class="unres">
        <li
          v-for="(e, k) in unresolved"
          :key="k"
        >
          {{ declarerLabel(e.from) }} → <code>{{ e.target.kind === 'unresolved' ? e.target.written : '' }}</code> · {{ relationWord(e) }} · <span class="off">{{ t.unresolved }}</span>
          <span class="help">{{ messages.project.unresolvedHelp }}</span>
        </li>
      </ul>
    </template>
    <p class="note">
      {{ t.overviewLegend }} {{ t.legend }}
    </p>
  </template>

  <template v-else>
    <p
      v-if="group !== undefined"
      class="meta"
    >
      {{ t.groupFilter(group) }} · <a :href="graphHref('table', by)">{{ t.toOverview }}</a>
    </p>
    <RelationsTable :rows="rows" />
  </template>
</template>

<style scoped>
.bar { display: flex; flex-wrap: wrap; gap: var(--s3); align-items: center; margin-bottom: var(--s4); }
.seg { display: flex; border: 1px solid var(--rule-strong); }
.seg button {
  padding: var(--s3) var(--s4);
  background: none;
  border: 0;
  border-right: 1px solid var(--rule-strong);
  color: var(--ink-dim);
  font-family: var(--face-text);
  font-size: var(--t-meta);
  letter-spacing: 0.06em;
  text-transform: uppercase;
  cursor: pointer;
}
.seg button:last-child { border-right: 0; }
.seg button[aria-pressed="true"] { background: var(--ink); color: var(--ground); font-weight: 700; }
.pick { display: flex; align-items: center; gap: var(--s3); }
.pick select {
  background: var(--ground);
  color: var(--ink);
  font-family: var(--face-text);
  font-size: var(--t-meta);
  padding: var(--s3);
  border: 1px solid var(--rule-strong);
  border-radius: var(--radius);
}
.warn { color: var(--copper); }
.graph { border: 1px solid var(--rule-soft); background: var(--ground-sunk); overflow-x: auto; overscroll-behavior-x: contain; margin-top: var(--s4); }
.graph svg { display: block; }
.graph text { font-family: var(--face-text); font-size: 13px; fill: var(--ink); }
.graph .lbl { font-size: 12px; fill: var(--ink-dim); letter-spacing: 0.04em; }
.graph .count { fill: var(--ink); font-weight: 700; }
.graph .n rect { fill: var(--ground); stroke: var(--rule-strong); }
.graph a:focus-visible rect, .graph a:hover rect { stroke: var(--accent); stroke-width: 2; }
.graph .n.todo rect, .graph .n.refused rect { stroke: var(--accent); }
.graph .n.watch rect { stroke: var(--copper); }
.graph .n.brick rect, .graph .n.source rect { stroke-dasharray: 4 3; }
.graph .e { stroke: var(--rule-strong); fill: none; }
.graph .e.known { stroke: var(--ink-dim); stroke-dasharray: 3 3; }
.graph .tip { fill: var(--rule-strong); }
.unres { margin: var(--s3) 0 0; padding: 0; list-style: none; }
.unres li { padding: var(--s3) 0; border-bottom: 1px dashed var(--rule-soft); overflow-wrap: anywhere; }
.unres .help { display: block; font-size: var(--t-meta); color: var(--ink-dim); }
.off { color: var(--copper); }
.note { max-width: 72ch; color: var(--ink-dim); font-size: var(--t-meta); margin: var(--s5) 0 0; padding-top: var(--s3); border-top: 1px dashed var(--rule-soft); }
</style>
