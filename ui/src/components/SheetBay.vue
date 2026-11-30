<script setup lang="ts">
// The bay (RFC 0013, DESIGN.md « The registry bay »): the viewer's
// collections, each with its count, always on screen. A count that could
// not be read is « — », never 0. Below 900px it is a row that scrolls.
import { messages } from "../messages";
import type { Route } from "../route";
import { projectsHref, todoHref } from "../route";

const props = defineProps<{
  route: Route;
  dashboard: boolean;
  /** `undefined`: not read, or unreadable. */
  projects: number | undefined;
  bricks: number | undefined;
  /** More bricks than the first page holds. */
  bricksMore: boolean;
  workspaces: number | undefined;
  teams: readonly { team: string; count: number }[];
}>();
const t = messages.bay;

const count = (n: number | undefined, more = false): string => (n === undefined ? t.unknown : `${String(n)}${more ? "+" : ""}`);

function current(target: "home" | "projects" | "bricks" | { team: string } | { todo: string }): "page" | undefined {
  const r = props.route;
  if (target === "home") {
    return r.page === "home" && props.dashboard ? "page" : undefined;
  }
  if (target === "projects") {
    return r.page === "projects" && r.team === undefined ? "page" : undefined;
  }
  if (target === "bricks") {
    return r.page === "bricks" || (r.page === "home" && !props.dashboard) ? "page" : undefined;
  }
  if ("team" in target) {
    return r.page === "projects" && r.team === target.team ? "page" : undefined;
  }
  return r.page === "todo" && r.team === target.todo ? "page" : undefined;
}
</script>

<template>
  <nav
    class="bay"
    :aria-label="t.label"
  >
    <template v-if="dashboard">
      <h2>{{ t.view }}</h2>
      <a
        href="#/"
        :aria-current="current('home')"
      ><span class="n">{{ t.home }}</span></a>
    </template>
    <h2>{{ t.catalogue }}</h2>
    <a
      :href="projectsHref()"
      :aria-current="current('projects')"
    ><span class="n">{{ t.projects }}</span><span class="ct">{{ count(projects) }}</span></a>
    <a
      href="#/briques"
      :aria-current="current('bricks')"
    ><span class="n">{{ t.bricks }}</span><span class="ct">{{ count(bricks, bricksMore) }}</span></a>
    <a
      v-if="dashboard"
      href="#/"
    ><span class="n">{{ t.workspaces }}</span><span class="ct">{{ count(workspaces) }}</span></a>
    <template
      v-for="g in teams"
      :key="g.team"
    >
      <h2>{{ t.team(g.team) }}</h2>
      <a
        :href="projectsHref(g.team)"
        :aria-current="current({ team: g.team })"
      ><span class="n">{{ t.projects }}</span><span class="ct">{{ count(g.count) }}</span></a>
      <a
        :href="todoHref(g.team)"
        :aria-current="current({ todo: g.team })"
      ><span class="n">{{ t.todo }}</span></a>
    </template>
  </nav>
</template>

<style scoped>
.bay { flex: 1 1 232px; max-width: 100%; border-right: 1px solid var(--rule-soft); padding-bottom: var(--s5); }
h2 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: 0;
  padding: var(--s5) var(--s5) var(--s2);
}
a {
  display: flex;
  gap: var(--s3);
  padding: var(--s2) var(--s5);
  color: var(--ink-dim);
  text-decoration: none;
  border-left: 1px solid transparent;
}
a:hover { color: var(--ink); }
.ct { margin-left: auto; font-variant-numeric: tabular-nums; }
/* Four channels (DESIGN.md): ink, crimson name, crimson edge, raised fill. */
a[aria-current] { color: var(--ink); background: var(--ground-raised); border-left-color: var(--accent); }
a[aria-current] .n { color: var(--accent); }
@media (max-width: 900px) {
  .bay { display: flex; align-items: baseline; overflow-x: auto; border-right: 0; border-bottom: 1px dashed var(--rule-soft); padding-bottom: 0; }
  h2 { padding: var(--s2) var(--s2) var(--s2) var(--s4); white-space: nowrap; }
  a { padding: var(--s2) var(--s3); white-space: nowrap; border-left: 0; border-bottom: 2px solid transparent; }
  a[aria-current] { border-bottom-color: var(--accent); }
  .ct { margin-left: 0; }
}
</style>
