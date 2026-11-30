<script setup lang="ts">
// The view centred on a project or a brick (RFC 0015 §4.2): who uses it on
// the left, what it uses on the right, one or two levels, at most 24 nodes
// per column then « et N autres » towards the table. A neighbour recentres,
// the centre opens its card. A centre the viewer does not list gives one
// text whether it is absent or unreadable, and no request (T3).
import { computed } from "vue";
import type { Brick, ProjectSummary, WorkspaceList } from "../client";
import { type Centre, type GraphNode, ego, declarerLabel, relationWord, rowsOf, stateWord, touchesCentre } from "../graph";
import { messages } from "../messages";
import { resolve } from "../relations";
import { navigate } from "../navigation";
import { type GraphView, egoHref, graphHref } from "../route";
import RelationsTable from "./RelationsTable.vue";

const props = defineProps<{
  projects: readonly ProjectSummary[];
  bricks: readonly Brick[];
  truncated: boolean;
  bricksUnread: boolean;
  kind: "project" | "brick" | "workspace";
  namespace: string;
  name: string;
  depth: 1 | 2;
  view: GraphView;
  /** RFC 0016: the viewer's workspaces, when the dashboard is on. */
  workspaces?: WorkspaceList | undefined;
}>();
const t = messages.graph;

const centre = computed((): Centre | undefined => {
  if (props.kind === "project") {
    const project = props.projects.find((p) => p.namespace === props.namespace && p.name === props.name);
    return project === undefined ? undefined : { kind: "project", project };
  }
  if (props.kind === "workspace") {
    // Only the viewer's own list: another's workspace is never found (T1).
    const workspace = props.workspaces?.items.find((w) => w.name === props.name);
    return workspace === undefined ? undefined : { kind: "workspace", workspace };
  }
  const brick = props.bricks.find((b) => b.namespace === props.namespace && b.name === props.name);
  return brick === undefined ? undefined : { kind: "brick", brick };
});
const edges = computed(() => resolve(props.projects, props.bricks, props.workspaces));
const view = computed(() => (centre.value === undefined ? undefined : ego(centre.value, edges.value, props.depth)));
const rows = computed(() => {
  const c = centre.value;
  return c === undefined ? [] : rowsOf(edges.value, (e) => touchesCentre(e, c));
});
const count = (side: "left" | "right"): number =>
  (view.value?.columns ?? []).filter((c) => c.side === side && c.level === 1).reduce((n, c) => n + c.nodes.length + c.more, 0);
const empty = computed(() => view.value !== undefined && view.value.columns.every((c) => c.nodes.length === 0) && view.value.unresolved.length === 0);

// The drawing: fixed columns, Utilisé par · centre · Utilise.
const W = 200;
const H = 44;
const GAP_X = 96;
const GAP_Y = 24;
const PAD = 24;
const HEAD = 28;

const picture = computed(() => {
  const v = view.value;
  if (v === undefined) {
    return undefined;
  }
  const left = v.columns.filter((c) => c.side === "left");
  const right = v.columns.filter((c) => c.side === "right");
  const all = [...left, { side: "centre" as const, level: 0, nodes: [v.centre], more: 0 }, ...right];
  const at = new Map<string, { x: number; y: number }>();
  const columns = all.map((c, i) => {
    const x = PAD + i * (W + GAP_X);
    const nodes = c.nodes.map((n, k) => {
      const y = PAD + HEAD + k * (H + GAP_Y);
      at.set(n.key, { x, y });
      return { n, x, y };
    });
    const more = c.more > 0 ? { x, y: PAD + HEAD + c.nodes.length * (H + GAP_Y) } : undefined;
    const heading = c.side === "centre" ? "" : `${t.columns[c.side]}${c.level === 2 ? ` · ${t.level2}` : ""}`;
    return { key: `${c.side}${String(c.level)}`, x, heading, nodes, more, count: c.more };
  });
  const rowsTall = Math.max(...all.map((c) => c.nodes.length + (c.more > 0 ? 1 : 0)), 1);
  const links = v.links.flatMap((l) => {
    const a = at.get(l.from);
    const b = at.get(l.to);
    if (a === undefined || b === undefined) {
      return [];
    }
    return [{ d: `M${String(a.x + W)},${String(a.y + H / 2)} L${String(b.x)},${String(b.y + H / 2)}`, known: !l.declared, label: relationWord(l.edge), lx: (a.x + W + b.x) / 2, ly: (a.y + b.y + H) / 2 - 6 }];
  });
  return {
    width: PAD * 2 + all.length * W + (all.length - 1) * GAP_X,
    height: PAD * 2 + HEAD + rowsTall * (H + GAP_Y),
    columns,
    links,
  };
});

function action(n: GraphNode, isCentre: boolean): string | undefined {
  if (n.href === undefined) {
    return undefined;
  }
  return isCentre ? t.openCard : t.recentre;
}

const tableHref = computed(() => egoHref(props.kind, props.namespace, props.name, props.depth, "table"));

function go(v: GraphView, depth: 1 | 2 = props.depth): void {
  navigate(egoHref(props.kind, props.namespace, props.name, depth, v));
}

function pickDepth(event: Event): void {
  go(props.view, event.target instanceof HTMLSelectElement && event.target.value === "2" ? 2 : 1);
}
</script>

<template>
  <div
    v-if="centre === undefined"
    class="panel"
  >
    <p>{{ kind === 'project' ? t.notListed : kind === 'workspace' ? t.workspaceNotListed : t.brickNotListed }}</p>
    <a :href="graphHref()">{{ t.toOverview }}</a>
  </div>

  <template v-else-if="view">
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
          :aria-pressed="props.view === v"
          @click="go(v)"
        >
          {{ t.views[v] }}
        </button>
      </div>
      <label class="pick">
        <span class="meta">{{ t.depth }}</span>
        <select
          :value="String(depth)"
          @change="pickDepth"
        >
          <option value="1">1</option>
          <option value="2">2</option>
        </select>
      </label>
      <a :href="graphHref()">{{ t.toOverview }}</a>
    </div>

    <!-- Said again on a change of depth or centre (RGAA 7.5). -->
    <p
      class="meta"
      role="status"
    >
      {{ view.centre.label }} · {{ t.egoSummary(count('left'), count('right')) }}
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
      v-if="empty"
      class="panel"
    >
      <p>{{ t.egoEmpty(view.centre.label) }}</p>
      <p>{{ t.emptyHint }}</p>
    </div>

    <template v-else-if="props.view === 'graph' && picture">
      <div class="graph">
        <svg
          :viewBox="`0 0 ${picture.width} ${picture.height}`"
          :width="picture.width"
          :height="picture.height"
          role="group"
          aria-labelledby="ego-title"
        >
          <title id="ego-title">{{ t.egoSvgTitle(view.centre.label) }}</title>
          <defs>
            <marker
              id="ego-arrow"
              viewBox="0 0 8 8"
              refX="8"
              refY="4"
              markerWidth="8"
              markerHeight="8"
              orient="auto"
            >
              <path
                d="M0,0 L8,4 L0,8 z"
                class="tip"
              />
            </marker>
          </defs>
          <g aria-hidden="true">
            <text
              v-for="c in picture.columns"
              :key="`h-${c.key}`"
              class="rank"
              :x="c.x"
              :y="PAD + 12"
            >{{ c.heading }}</text>
            <template
              v-for="(l, k) in picture.links"
              :key="k"
            >
              <path
                class="e"
                :class="{ known: l.known }"
                :d="l.d"
                marker-end="url(#ego-arrow)"
              />
            </template>
          </g>
          <!-- Tab order: column by column, from left to right. -->
          <template
            v-for="c in picture.columns"
            :key="c.key"
          >
            <a
              v-for="p in c.nodes"
              :key="p.n.key"
              class="n"
              :class="[p.n.nature, p.n.state, { centre: c.heading === '' }]"
              :href="p.n.href"
              :role="p.n.href ? undefined : 'img'"
              :aria-label="t.nodeLabel(p.n.label, t.nature[p.n.nature], stateWord(p.n), action(p.n, c.heading === '')) + (c.heading === '' ? '' : `, ${c.heading.toLowerCase()}`)"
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
            <a
              v-if="c.more"
              class="more"
              :href="tableHref"
            >
              <text
                :x="c.more.x + 12"
                :y="c.more.y + 24"
              >{{ t.more(c.count) }}</text>
            </a>
          </template>
        </svg>
      </div>
      <template v-if="view.unresolved.length > 0">
        <p class="meta">
          {{ t.unresolvedTitle(view.unresolved.length) }}
        </p>
        <ul class="unres">
          <li
            v-for="(e, k) in view.unresolved"
            :key="k"
          >
            {{ declarerLabel(e.from) }} → <code>{{ e.target.kind === 'unresolved' ? e.target.written : '' }}</code> · {{ relationWord(e) }} · <span class="off">{{ t.unresolved }}</span>
            <span class="help">{{ messages.project.unresolvedHelp }}</span>
          </li>
        </ul>
      </template>
      <p class="note">
        {{ t.legend }}
      </p>
    </template>

    <RelationsTable
      v-else
      :rows="rows"
    />
  </template>
</template>

<style scoped>
.bar { display: flex; flex-wrap: wrap; gap: var(--s4); align-items: center; margin-bottom: var(--s4); }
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
.graph .rank { font-size: 12px; fill: var(--ink-dim); letter-spacing: 0.14em; text-transform: uppercase; }
.graph .n rect { fill: var(--ground); stroke: var(--rule-strong); }
.graph .n.centre rect { stroke-width: 2; }
.graph a:focus-visible rect, .graph a:hover rect { stroke: var(--accent); stroke-width: 2; }
.graph .n.todo rect, .graph .n.refused rect { stroke: var(--accent); }
.graph .n.watch rect { stroke: var(--copper); }
.graph .n.brick rect, .graph .n.source rect { stroke-dasharray: 4 3; }
.graph .more text { fill: var(--accent); text-decoration: underline; }
.graph .e { stroke: var(--rule-strong); fill: none; }
.graph .e.known { stroke: var(--ink-dim); stroke-dasharray: 3 3; }
.graph .tip { fill: var(--rule-strong); }
.unres { margin: var(--s3) 0 0; padding: 0; list-style: none; }
.unres li { padding: var(--s3) 0; border-bottom: 1px dashed var(--rule-soft); overflow-wrap: anywhere; }
.unres .help { display: block; font-size: var(--t-meta); color: var(--ink-dim); }
.off { color: var(--copper); }
.note { max-width: 72ch; color: var(--ink-dim); font-size: var(--t-meta); margin: var(--s5) 0 0; padding-top: var(--s3); border-top: 1px dashed var(--rule-soft); }
</style>
