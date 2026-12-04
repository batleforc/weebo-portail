<script setup lang="ts">
// Déploiements (RFC 0017 §4.2, §4.5, phase 4): one row per Argo CD
// Application, from the projects and bricks the person already lists
// (threat T8: this page reads nothing of its own). The state in words and
// in the default order, never by colour alone; the counts are a permanent
// `status` region, so a change of filter is announced (RGAA 7.5).
import { computed, ref } from "vue";
import type { Brick, ProjectSummary } from "../client";
import { type DeployRow, type SortDir, type SortKey, countRows, deploymentRows, filterRows, rowTeams, sortRows } from "../deployments";
import { formatDate, messages } from "../messages";
import { stateWord } from "../projects";
import type { TeamFilter } from "../queue";
import { brickHref, projectHref } from "../route";
import StateMatrix from "./StateMatrix.vue";
import TeamSelect from "./TeamSelect.vue";

const props = defineProps<{
  projects: readonly ProjectSummary[];
  bricks: readonly Brick[];
  bricksUnread: boolean;
  bricksTruncated: boolean;
  truncated: boolean;
}>();
const t = messages.deployments;
const platform = messages.dashboard.filterPlatform;

const filter = ref<TeamFilter>({ kind: "all" });
const behindOnly = ref(false);
const sort = ref<{ key: SortKey; dir: SortDir }>({ key: "state", dir: "ascending" });

const all = computed(() => deploymentRows(props.projects, props.bricks));
const teams = computed(() => rowTeams(all.value));
const inTeam = computed(() => filterRows(all.value, filter.value, false));
const shown = computed(() => sortRows(filterRows(inTeam.value, filter.value, behindOnly.value), sort.value.key, sort.value.dir, platform));
const counts = computed(() => countRows(inTeam.value));
/** Applications past a project's 32 (RFC 0017 §4.4): not in `deploy`, so said, not counted. */
const omitted = computed(() =>
  filter.value.kind === "platform"
    ? 0
    : props.projects
      .filter((p) => filter.value.kind === "all" || (filter.value.kind === "team" && p.team === filter.value.team))
      .reduce((n, p) => n + (p.facetsOmitted?.total ?? 0), 0),
);
const said = computed(() => `${t.summary(counts.value.behind, counts.value.notComparable, counts.value.total)}${behindOnly.value ? t.shown(shown.value.length) : ""}`);

const COLS: SortKey[] = ["name", "component", "team", "version", "state", "deployedAt"];

function sortBy(key: SortKey): void {
  sort.value = { key, dir: sort.value.key === key && sort.value.dir === "ascending" ? "descending" : "ascending" };
}

/** Pattern, word and hue (Three Channel) for a judged state; the others are a dim word. */
function kindOf(r: DeployRow): "ok" | "stale" | undefined {
  return r.state === "upToDate" ? "ok" : r.state === "behind" ? "stale" : undefined;
}
</script>

<template>
  <div class="tools">
    <TeamSelect
      v-model="filter"
      :teams="teams"
    />
    <label class="only">
      <input
        v-model="behindOnly"
        type="checkbox"
      >
      {{ t.behindOnly }}
    </label>
    <!-- Always in the page, so a change of count is announced (RGAA 7.5). -->
    <p
      class="count"
      role="status"
    >
      {{ said }}
    </p>
  </div>
  <p
    v-if="bricksUnread"
    class="meta warn"
  >
    {{ t.bricksUnread }}
  </p>
  <p
    v-if="all.length === 0"
    class="panel"
  >
    {{ bricksUnread ? t.emptyProjects : t.empty }}
  </p>
  <p
    v-else-if="shown.length === 0"
    class="meta"
  >
    {{ t.noMatch }}
  </p>
  <!-- RGAA 12.13: a scrolling region reachable and named for the keyboard. -->
  <div
    v-else
    class="table-wrap"
    role="region"
    tabindex="0"
    :aria-label="t.region"
  >
    <table>
      <caption class="visually-hidden">
        {{ t.caption(t.cols[sort.key], sort.dir === "ascending") }}
      </caption>
      <thead>
        <tr>
          <th
            v-for="c in COLS"
            :key="c"
            scope="col"
            :class="`c-${c}`"
            :aria-sort="sort.key === c ? sort.dir : undefined"
          >
            <button
              type="button"
              class="sort"
              @click="sortBy(c)"
            >
              {{ t.cols[c] }}<span
                class="arrow"
                aria-hidden="true"
              >{{ sort.key !== c ? " ↕" : sort.dir === "ascending" ? " ↑" : " ↓" }}</span>
            </button>
          </th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="r in shown"
          :key="r.name"
        >
          <th
            scope="row"
            class="name"
          >
            {{ r.name }}
          </th>
          <td class="name">
            <a
              v-if="r.kind === 'brick'"
              :href="brickHref(r.namespace, r.owner)"
            >{{ t.brick(r.owner) }}</a>
            <a
              v-else
              :href="projectHref(r.namespace, r.owner, 'deploiement')"
            >{{ r.owner }}</a>
          </td>
          <td>{{ r.team ?? platform }}</td>
          <td class="mono">
            <template v-if="r.version">
              {{ r.version }}
            </template>
            <span
              v-else
              class="dim"
            ><span aria-hidden="true">—</span><span class="visually-hidden">{{ t.noVersion }}</span></span>
          </td>
          <td class="c-state">
            <StateMatrix
              v-if="kindOf(r)"
              :kind="kindOf(r) ?? 'ok'"
              :word="stateWord(r.state)"
            />
            <span
              v-else
              class="unjudged"
            >{{ stateWord(r.state) }}</span>
          </td>
          <td class="mono">
            {{ r.deployedAt ? formatDate(r.deployedAt) : t.never }}
          </td>
        </tr>
      </tbody>
    </table>
  </div>
  <p
    v-if="omitted > 0"
    class="meta"
  >
    {{ t.omitted(omitted) }}
  </p>
  <p
    v-if="truncated"
    class="meta"
  >
    {{ t.truncated }}
  </p>
  <p
    v-if="bricksTruncated"
    class="meta"
  >
    {{ t.bricksTruncated }}
  </p>
</template>

<style scoped>
.tools { display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--s3) var(--s5); margin: var(--s4) 0 var(--s3); }
.tools :deep(.team) { margin: 0; }
.only { display: inline-flex; align-items: center; gap: var(--s2); font-size: var(--t-row); }
.count { margin: 0 0 0 auto; font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-dim); }
.warn { color: var(--copper); }
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; min-width: 720px; border-collapse: collapse; font-size: var(--t-row); }
thead th {
  font-size: var(--t-meta);
  font-weight: 400;
  text-align: left;
  padding: 0 var(--s3) var(--s2) 0;
  border-bottom: 1px solid var(--rule-strong);
  white-space: nowrap;
}
.sort {
  background: none;
  border: 0;
  padding: 0;
  font: inherit;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  cursor: pointer;
}
.sort:hover, th[aria-sort] .sort { color: var(--ink); }
/* Every header says it sorts, not only the active one. */
th:not([aria-sort]) .arrow { opacity: 0.6; }
tbody th, tbody td {
  text-align: left;
  font-weight: 400;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  vertical-align: baseline;
}
tbody tr:hover { background: var(--ground-raised); }
tbody tr:hover th, tbody tr:hover td { border-bottom-style: solid; border-bottom-color: var(--rule-strong); }
.name { overflow-wrap: anywhere; }
.name a { color: var(--ink); }
.mono { font-variant-numeric: tabular-nums; white-space: nowrap; }
.c-state { white-space: nowrap; }
/* The pattern has no text baseline: centred on the line, or it hangs below the row. */
.c-state :deep(.state), .unjudged { vertical-align: middle; }
.dim { color: var(--ink-dim); }
/* Not judged: StateMatrix's word without its pattern, aligned on the others' words. */
.unjudged {
  display: inline-flex;
  align-items: center;
  min-height: 17px;
  padding-left: calc(17px + var(--s2));
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
@media (max-width: 900px) {
  .count { margin-left: 0; flex-basis: 100%; }
}
</style>
