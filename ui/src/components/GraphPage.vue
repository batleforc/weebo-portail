<script setup lang="ts">
// The Graphe page (RFC 0014 §4.2, §5.3): the projects the viewer reads,
// their declared relations (solid) and the links the cluster knows (dashed),
// drawn in SVG from left to right, and the same relations as a table. The
// table is the complete representation (RGAA): past 150 nodes it is the
// only one. The view and the team are in the address. Every name is text,
// never markup (T7); every href comes from a listed project or brick.
import { computed, ref } from "vue";
import type { Brick, ProjectSummary } from "../client";
import { type SortKey, type StateFilter, listOf } from "../catalogue";
import { type GraphNode, MAX_DRAWN, type Row, type State, graphOf, projectLabel, rowAction, rowRank, rowsOf } from "../graph";
import { layout } from "../layout";
import { messages } from "../messages";
import { type Edge, declared, resolve } from "../relations";
import { type GraphView, graphHref } from "../route";
import ListTools from "./ListTools.vue";
import StateMatrix from "./StateMatrix.vue";

const props = defineProps<{
  projects: readonly ProjectSummary[];
  bricks: readonly Brick[];
  /** The list of projects held more than one page: the graph is partial. */
  truncated: boolean;
  bricksUnread: boolean;
  view: GraphView;
  team?: string | undefined;
  teams: readonly string[];
}>();
const t = messages.graph;

const edges = computed(() => resolve(props.projects, props.bricks));
const graph = computed(() => graphOf(props.projects, edges.value, props.team));
const tooBig = computed(() => graph.value.nodes.length > MAX_DRAWN);
const drawn = computed(() => props.view === "graph" && !tooBig.value);

const counts = computed(() => ({
  projects: graph.value.nodes.filter((n) => n.nature === "project").length,
  bricks: graph.value.nodes.filter((n) => n.nature !== "project").length,
}));

/** `À faire` in pattern, word and hue, as the catalogue's rows (Three Channel). */
const KIND: Record<State, "attention" | "stale" | "ok" | undefined> = { todo: "attention", refused: "attention", watch: "stale", ok: "ok", none: undefined };

function stateWord(n: GraphNode): string {
  return (n.nature === "project" ? t.states : t.brickStates)[n.state];
}

function relationWord(e: Edge): string {
  return e.type === "consumesApi" && e.api !== undefined ? t.consumesApi(e.api) : t.relation[e.type];
}

// The drawing: fixed boxes on a grid of ranks.
const W = 200;
const H = 44;
const GAP_X = 96;
const GAP_Y = 36;
const PAD = 24;

const picture = computed(() => {
  const g = graph.value;
  const placed = layout(
    g.nodes.length,
    g.links.map((l) => ({ from: l.from, to: l.to })),
  );
  const x = (i: number): number => PAD + (placed.rank[i] ?? 0) * (W + GAP_X);
  const y = (i: number): number => PAD + (placed.order[i] ?? 0) * (H + GAP_Y);
  const rows = placed.order.reduce((m, o) => Math.max(m, o + 1), 0);
  // Tab order follows the ranks, then the rows (§6.P.7).
  const nodes = g.nodes
    .map((n, i) => ({ n, i, x: x(i), y: y(i) }))
    .sort((a, b) => (placed.rank[a.i] ?? 0) - (placed.rank[b.i] ?? 0) || (placed.order[a.i] ?? 0) - (placed.order[b.i] ?? 0));
  // `layout` drops self-loops only; the others keep their input order.
  const kept = g.links.filter((l) => l.from !== l.to);
  const links = placed.edges.map((e, k) => {
    const link = kept[k];
    const [a, b] = e.reversed ? [e.to, e.from] : [e.from, e.to];
    const x1 = x(a) + W;
    const y1 = y(a) + H / 2;
    const x2 = x(b);
    const y2 = y(b) + H / 2;
    return {
      d: `M${String(x1)},${String(y1)} L${String(x2)},${String(y2)}`,
      known: link === undefined || !declared(link.edge) || e.reversed,
      reversed: e.reversed,
      label: link === undefined ? "" : relationWord(link.edge),
      lx: (x1 + x2) / 2,
      ly: (y1 + y2) / 2 - 6,
    };
  });
  return {
    width: PAD * 2 + placed.ranks * W + Math.max(0, placed.ranks - 1) * GAP_X,
    height: PAD * 2 + rows * H + Math.max(0, rows - 1) * GAP_Y,
    nodes,
    links,
  };
});

// The Tableau view: the same edges, with the catalogue's tools.
const text = ref("");
const state = ref<StateFilter>("all");
const sort = ref<SortKey>("state");
const rows = computed(() => rowsOf(edges.value, props.team));
const target = (r: Row): string => r.to?.label ?? (r.edge.target.kind === "unresolved" ? r.edge.target.written : "");
const shown = computed(() =>
  listOf(rows.value, { text: text.value, state: state.value, sort: sort.value }, {
    words: (r) => [r.from.label, relationWord(r.edge), target(r)],
    action: rowAction,
    name: (r) => r.from.label,
    rank: rowRank,
  }),
);
const unresolvedCount = computed(() => rows.value.filter((r) => r.to === undefined).length);
const caption = computed(() => t.caption(shown.value.length, rows.value.length, unresolvedCount.value, sort.value === "state"));

function go(view: GraphView, team?: string): void {
  window.location.hash = graphHref(view, team);
}

function pickTeam(event: Event): void {
  const v = event.target instanceof HTMLSelectElement ? event.target.value : "";
  go(props.view, v === "" ? undefined : v);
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
        @click="go(v, team)"
      >
        {{ t.views[v] }}
      </button>
    </div>
    <label class="team">
      <span class="meta">{{ t.team }}</span>
      <select
        :value="team ?? ''"
        @change="pickTeam"
      >
        <option value="">{{ t.allTeams }}</option>
        <option
          v-for="x in teams"
          :key="x"
          :value="x"
        >{{ x }}</option>
      </select>
    </label>
  </div>

  <!-- Said again on a change of team, the drawing being silent (RGAA 7.5). -->
  <p
    class="meta"
    role="status"
  >
    {{ t.summary(counts.projects, counts.bricks, graph.links.length + graph.unresolved.length, graph.unresolved.length) }}<template v-if="graph.alone > 0">
      · {{ t.alone(graph.alone) }}
    </template>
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
    v-if="rows.length === 0"
    class="panel"
  >
    <p>{{ t.empty }}</p>
    <p>{{ t.emptyHint }}</p>
  </div>

  <template v-else-if="drawn">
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
        <!-- The table says every edge in words: the strokes are decoration to a screen reader. -->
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
              class="lbl"
              :x="l.lx"
              :y="l.ly"
              text-anchor="middle"
            >{{ l.label }}</text>
          </template>
        </g>
        <a
          v-for="p in picture.nodes"
          :key="p.n.key"
          class="n"
          :class="[p.n.nature, p.n.state]"
          :href="p.n.href"
          :role="p.n.href ? undefined : 'img'"
          :aria-label="t.nodeLabel(p.n.label, t.nature[p.n.nature], stateWord(p.n))"
        >
          <rect
            :x="p.x"
            :y="p.y"
            :width="W"
            :height="H"
          />
          <text
            :x="p.x + 12"
            :y="p.y + 19"
          >{{ p.n.label.length > 24 ? `${p.n.label.slice(0, 23)}…` : p.n.label }}</text>
          <text
            class="lbl"
            :x="p.x + 12"
            :y="p.y + 35"
          >{{ t.nature[p.n.nature] }} · {{ stateWord(p.n) }}</text>
        </a>
      </svg>
    </div>
    <template v-if="graph.unresolved.length > 0">
      <p class="meta">
        {{ t.unresolvedTitle(graph.unresolved.length) }}
      </p>
      <ul class="unres">
        <li
          v-for="(e, k) in graph.unresolved"
          :key="k"
        >
          {{ projectLabel(e.from) }} → <code>{{ e.target.kind === 'unresolved' ? e.target.written : '' }}</code> · {{ relationWord(e) }} · <span class="off">{{ t.unresolved }}</span>
          <span class="help">{{ messages.project.unresolvedHelp }}</span>
        </li>
      </ul>
    </template>
    <p class="note">
      {{ t.legend }}
    </p>
  </template>

  <template v-else>
    <p
      v-if="view === 'graph' && tooBig"
      class="panel"
    >
      {{ t.tooBig(graph.nodes.length) }}
    </p>
    <ListTools
      v-model:text="text"
      v-model:state="state"
      v-model:sort="sort"
      :hint="t.filterHint"
      :said="caption"
      :shown="shown.length"
      :no-match="t.noMatch"
    />
    <div
      v-if="shown.length > 0"
      class="table-wrap"
    >
      <table>
        <caption>{{ caption }}</caption>
        <thead>
          <tr>
            <th scope="col">
              {{ t.cols.from }}
            </th>
            <th scope="col">
              {{ t.cols.relation }}
            </th>
            <th scope="col">
              {{ t.cols.to }}
            </th>
            <th scope="col">
              {{ t.cols.state }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="(r, k) in shown"
            :key="k"
          >
            <th scope="row">
              <a :href="r.from.href">{{ r.from.label }}</a>
            </th>
            <td>{{ relationWord(r.edge) }}</td>
            <td>
              <a
                v-if="r.to?.href"
                :href="r.to.href"
              >{{ r.to.label }}</a>
              <template v-else>
                {{ target(r) }}
              </template>
            </td>
            <td>
              <span
                v-if="r.to === undefined"
                class="off"
              >{{ t.unresolved }}</span>
              <StateMatrix
                v-else-if="KIND[r.to.state]"
                :kind="KIND[r.to.state] ?? 'ok'"
                :word="stateWord(r.to)"
              />
              <template v-else>
                {{ stateWord(r.to) }}
              </template>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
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
.team { display: flex; align-items: center; gap: var(--s3); }
.team select {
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
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; min-width: 640px; border-collapse: collapse; font-size: var(--t-row); }
caption { text-align: left; color: var(--ink-dim); font-size: var(--t-body); padding-bottom: var(--s3); }
thead th {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-align: left;
  padding: 0 var(--s3) var(--s2) 0;
  border-bottom: 1px solid var(--rule-strong);
}
tbody th, tbody td {
  text-align: left;
  font-weight: 400;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  overflow-wrap: anywhere;
}
</style>
