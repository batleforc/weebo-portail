<script setup lang="ts">
// The bay (RFC 0013, DESIGN.md « The registry bay »): the viewer's
// collections, each with its count, always on screen. A count that could
// not be read is « — », never 0. Below 900px it is a row that scrolls.
import { messages } from "../messages";
import type { Route } from "../route";
import { blockingHref, deploymentsHref, graphHref, projectsHref, todoHref, workspacesHref } from "../route";

const props = defineProps<{
  route: Route;
  dashboard: boolean;
  /** `undefined`: not read, or unreadable. */
  projects: number | undefined;
  bricks: number | undefined;
  /** More bricks than the first page holds. */
  bricksMore: boolean;
  workspaces: number | undefined;
  /** Rows of « Ce qui bloque »; `undefined` until the home page has read them. */
  blocking: number | undefined;
  teams: readonly { team: string; count: number }[];
}>();
const t = messages.bay;

const count = (n: number | undefined, more = false): string => (n === undefined ? t.unknown : `${String(n)}${more ? "+" : ""}`);
/** What a screen reader says for the count: « — » is not a number (RGAA 6.1). */
const spoken = (n: number | undefined, more = false): string => ` ${n === undefined ? t.unknownSpoken : t.spokenCount(n, more)}`;

/** Already at `/ce-qui-bloque`: the focus moves to the queue. */
function again(): void {
  if (window.location.pathname === blockingHref()) {
    document.getElementById("bloque")?.focus();
  }
}

function current(target: "home" | "blocking" | "graph" | "deployments" | "workspaces" | "projects" | "bricks" | { team: string } | { todo: string }): "page" | "true" | undefined {
  const r = props.route;
  if (target === "home" || target === "blocking") {
    return r.page === "home" && props.dashboard && (r.at === "bloque") === (target === "blocking") ? "page" : undefined;
  }
  if (target === "graph") {
    return r.page === "graph" ? "page" : r.page === "egoGraph" ? "true" : undefined;
  }
  if (target === "deployments") {
    return r.page === "deployments" ? "page" : undefined;
  }
  if (target === "workspaces") {
    return r.page === "workspaces" ? "page" : undefined;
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
    <!-- Groups are not headings: the bay precedes the page's h1 (RGAA 9.1). -->
    <!-- RFC 0014 §6.4: the group leaves the dashboard for « Graphe » alone, which reads only the catalogue. -->
    <p
      id="bay-view"
      class="grp"
    >
      {{ t.view }}
    </p>
    <ul aria-labelledby="bay-view">
      <template v-if="dashboard">
        <li>
          <a
            href="/"
            :aria-current="current('home')"
          ><span class="n">{{ t.home }}</span></a>
        </li>
        <li>
          <a
            :href="blockingHref()"
            :aria-current="current('blocking')"
            @click="again"
          ><span class="n">{{ t.blocking }}</span><span
            class="ct"
            aria-hidden="true"
          >{{ count(blocking) }}</span><span class="visually-hidden">{{ spoken(blocking) }}</span></a>
        </li>
      </template>
      <li>
        <a
          :href="graphHref()"
          :aria-current="current('graph')"
        ><span class="n">{{ t.graph }}</span></a>
      </li>
      <li>
        <a
          :href="deploymentsHref()"
          :aria-current="current('deployments')"
        ><span class="n">{{ t.deployments }}</span></a>
      </li>
    </ul>
    <p
      id="bay-catalogue"
      class="grp"
    >
      {{ t.catalogue }}
    </p>
    <ul aria-labelledby="bay-catalogue">
      <li>
        <a
          :href="projectsHref()"
          :aria-current="current('projects')"
        ><span class="n">{{ t.projects }}</span><span
          class="ct"
          aria-hidden="true"
        >{{ count(projects) }}</span><span class="visually-hidden">{{ spoken(projects) }}</span></a>
      </li>
      <li>
        <a
          href="/briques"
          :aria-current="current('bricks')"
        ><span class="n">{{ t.bricks }}</span><span
          class="ct"
          aria-hidden="true"
        >{{ count(bricks, bricksMore) }}</span><span class="visually-hidden">{{ spoken(bricks, bricksMore) }}</span></a>
      </li>
      <li v-if="dashboard">
        <a
          :href="workspacesHref()"
          :aria-current="current('workspaces')"
        ><span class="n">{{ t.workspaces }}</span><span
          class="ct"
          aria-hidden="true"
        >{{ count(workspaces) }}</span><span class="visually-hidden">{{ spoken(workspaces) }}</span></a>
      </li>
    </ul>
    <template
      v-for="g in teams"
      :key="g.team"
    >
      <p
        :id="`bay-team-${g.team}`"
        class="grp"
      >
        {{ t.team(g.team) }}
      </p>
      <ul :aria-labelledby="`bay-team-${g.team}`">
        <li>
          <a
            :href="projectsHref(g.team)"
            :aria-current="current({ team: g.team })"
          ><span class="n">{{ t.projects }}<span class="visually-hidden"> · {{ t.team(g.team) }}</span></span><span
            class="ct"
            aria-hidden="true"
          >{{ count(g.count) }}</span><span class="visually-hidden">{{ spoken(g.count) }}</span></a>
        </li>
        <li>
          <a
            :href="todoHref(g.team)"
            :aria-current="current({ todo: g.team })"
          ><span class="n">{{ t.todo }}<span class="visually-hidden"> · {{ t.team(g.team) }}</span></span></a>
        </li>
      </ul>
    </template>
  </nav>
</template>

<style scoped>
.bay { flex: 1 1 232px; max-width: 100%; border-right: 1px solid var(--rule-soft); padding-bottom: var(--s5); }
ul { list-style: none; margin: 0; padding: 0; }
.grp {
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
/* Stays on screen while the page scrolls; scrolls itself when taller than the window. */
@media (min-width: 901px) {
  .bay { position: sticky; top: 0; max-height: 100vh; overflow-y: auto; }
}
@media (max-width: 900px) {
  .bay { display: flex; align-items: baseline; overflow-x: auto; border-right: 0; border-bottom: 1px dashed var(--rule-soft); padding-block: 4px 0; }
  .bay ul { display: flex; }
  a { outline-offset: -2px; }
  .grp { padding: var(--s2) var(--s2) var(--s2) var(--s4); white-space: nowrap; }
  a { padding: var(--s2) var(--s3); white-space: nowrap; border-left: 0; border-bottom: 2px solid transparent; }
  a[aria-current] { border-bottom-color: var(--accent); }
  .ct { margin-left: 0; }
}
</style>
