<script setup lang="ts">
// The projects of the catalogue (RFC 0013 §4.2): one list for one's team,
// the shares (said in words) and the public ones, grouped by team; a row
// says the state of Code, Build and Déploiement without opening the
// project; a refused project keeps its row, with its reason. The filter is
// compared in memory and never leaves the browser.
import { computed, ref } from "vue";
import type { ProjectSummary } from "../client";
import { type Mark, type SortKey, type StateFilter, buildMark, codeMark, deployMark, groupsOf } from "../catalogue";
import { messages } from "../messages";
import { shortCommit } from "../projects";
import { projectHref } from "../route";
import StateMatrix from "./StateMatrix.vue";

const props = defineProps<{ projects: readonly ProjectSummary[]; team?: string | undefined }>();
const t = messages.projects;

const text = ref("");
const state = ref<StateFilter>("all");
const sort = ref<SortKey>("state");
const STATES: readonly StateFilter[] = ["all", "action", "ok"];

const inTeam = computed(() => (props.team === undefined ? props.projects : props.projects.filter((p) => p.team === props.team)));
const groups = computed(() => groupsOf(props.projects, { text: text.value, state: state.value, sort: sort.value, team: props.team }));
const shown = computed(() => groups.value.reduce((n, g) => n + g.items.length, 0));

function stateWord(p: ProjectSummary): string {
  if (p.ready === true) {
    return t.ready;
  }
  return p.ready === false ? t.refused : t.pending;
}

/** A dimension's mark: pattern, word and hue (Three Channel); nothing judged is a dash. */
function mark(m: Mark, words: Record<Exclude<Mark, "none">, string>): { kind: "ok" | "stale" | "attention"; word: string } | undefined {
  switch (m) {
    case "todo":
      return { kind: "attention", word: words.todo };
    case "watch":
      return { kind: "stale", word: words.watch };
    case "ok":
      return { kind: "ok", word: words.ok };
    case "none":
      return undefined;
  }
}

/** What the project is, under its name: description, type, lifecycle. */
function facts(p: ProjectSummary): string {
  return [p.description, p.type, p.lifecycle].filter((v) => v != null && v !== "").join(" · ");
}

function clear(): void {
  text.value = "";
  state.value = "all";
}
</script>

<template>
  <div class="bar">
    <label class="find">
      <span class="meta">{{ t.filter }}<span class="visually-hidden"> ({{ t.filterHint }})</span></span>
      <input
        v-model="text"
        type="search"
        autocomplete="off"
        spellcheck="false"
        :placeholder="t.filterHint"
      >
    </label>
    <div
      class="seg"
      role="group"
      :aria-label="t.stateGroup"
    >
      <button
        v-for="s in STATES"
        :key="s"
        type="button"
        :aria-pressed="state === s"
        @click="state = s"
      >
        {{ t.states[s] }}
      </button>
    </div>
    <label class="sort">
      <span class="meta">{{ t.sort }}</span>
      <select v-model="sort">
        <option value="state">{{ t.sortState }}</option>
        <option value="name">{{ t.sortName }}</option>
      </select>
    </label>
  </div>
  <!-- Always in the page, so a change of count is announced (RGAA 7.5). -->
  <p
    class="visually-hidden"
    role="status"
  >
    {{ shown === 0 ? t.noMatch : t.caption(shown, inTeam.length, sort === "state") }}
  </p>
  <div
    v-if="shown === 0"
    class="panel"
  >
    <p>{{ t.noMatch }}</p>
    <button
      type="button"
      class="ctl"
      @click="clear"
    >
      {{ t.clear }}
    </button>
  </div>
  <div
    v-else
    class="table-wrap"
  >
    <table>
      <caption>{{ t.caption(shown, inTeam.length, sort === "state") }}</caption>
      <thead>
        <tr>
          <th
            scope="col"
            class="c-state"
          >
            {{ t.colState }}
          </th>
          <th scope="col">
            {{ t.colProject }}
          </th>
          <th
            scope="col"
            class="c-mark"
          >
            {{ t.colCode }}
          </th>
          <th
            scope="col"
            class="c-mark"
          >
            {{ t.colBuild }}
          </th>
          <th
            scope="col"
            class="c-mark"
          >
            {{ t.colDeploy }}
          </th>
          <th
            scope="col"
            class="c-drop"
          >
            {{ t.colForges }}
          </th>
          <th
            scope="col"
            class="c-drop"
          >
            {{ t.colCommit }}
          </th>
        </tr>
      </thead>
      <tbody
        v-for="g in groups"
        :key="g.team ?? ''"
      >
        <tr class="grp">
          <th
            colspan="7"
            scope="rowgroup"
          >
            {{ t.group(g.team, g.items.length, g.action) }}
          </th>
        </tr>
        <tr
          v-for="p in g.items"
          :key="`${p.namespace}/${p.name}`"
        >
          <td class="c-state">
            <StateMatrix
              :kind="p.ready === true ? 'ok' : 'attention'"
              :word="stateWord(p)"
            />
          </td>
          <th
            scope="row"
            class="name"
          >
            <a :href="projectHref(p.namespace, p.name)">{{ p.name }}</a>
            <span
              v-if="p.ready === false"
              class="sub refused"
            >{{ t.notConfirmed }}<span lang="en">{{ p.reason }}</span></span>
            <span
              v-else-if="p.ready !== true"
              class="sub refused"
            >{{ t.pendingNote }}</span>
            <span
              v-else-if="facts(p)"
              class="sub"
            >{{ facts(p) }}</span>
            <span
              v-if="p.shared"
              class="note"
            >{{ t.shared }}</span>
          </th>
          <td
            v-for="(m, i) in [mark(codeMark(p), t.marks), mark(buildMark(p), t.build), mark(deployMark(p), t.marks)]"
            :key="i"
            class="c-mark"
          >
            <StateMatrix
              v-if="m"
              :kind="m.kind"
              :word="m.word"
            />
            <span
              v-else
              class="none"
            ><span aria-hidden="true">—</span><span class="visually-hidden">{{ t.notJudged }}</span></span>
          </td>
          <td class="c-drop">
            {{ p.forges.join(" ") }}
          </td>
          <td class="c-drop commit">
            {{ shortCommit(p.head) ?? "" }}
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.bar { display: flex; flex-wrap: wrap; gap: var(--s3); align-items: center; margin-bottom: var(--s4); }
.find {
  flex: 1 1 320px;
  display: flex;
  align-items: center;
  gap: var(--s3);
  border: 1px solid var(--rule-strong);
  padding: 0 var(--s3);
  background: var(--ground-sunk);
}
.find input {
  flex: 1;
  min-width: 0;
  border: 0;
  background: none;
  color: var(--ink);
  font-family: var(--face-text);
  font-size: var(--t-row);
  padding: var(--s3) 0;
}
.find input::placeholder { color: var(--ink-dim); opacity: 1; }
.seg { display: flex; border: 1px solid var(--rule-strong); }
.seg button {
  flex: 1;
  padding: var(--s3);
  background: none;
  border: 0;
  border-right: 1px solid var(--rule-strong);
  color: var(--ink-dim);
  font-family: var(--face-text);
  font-size: var(--t-meta);
  letter-spacing: 0.06em;
  text-transform: uppercase;
  white-space: nowrap;
  cursor: pointer;
}
.seg button:last-child { border-right: 0; }
.seg button:hover { color: var(--ink); }
.seg button[aria-pressed="true"] { background: var(--ink); color: var(--ground); font-weight: 700; }
.sort { display: flex; align-items: center; gap: var(--s3); }
.sort select {
  background: var(--ground);
  color: var(--ink);
  font-family: var(--face-text);
  font-size: var(--t-meta);
  letter-spacing: 0.06em;
  text-transform: uppercase;
  padding: var(--s3);
  border: 1px solid var(--rule-strong);
  border-radius: var(--radius);
}
.panel p { margin: 0 0 var(--s3); }
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
/* Wide content scrolls in its own container (DESIGN.md), it is not squeezed. */
table { width: 100%; min-width: 640px; border-collapse: collapse; font-size: var(--t-row); }
caption {
  text-align: left;
  color: var(--ink-dim);
  font-size: var(--t-body);
  padding-bottom: var(--s3);
}
thead th {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-align: left;
  padding: 0 var(--s3) var(--s2) 0;
  border-bottom: 1px solid var(--rule-strong);
  white-space: nowrap;
}
tbody th, tbody td {
  text-align: left;
  font-weight: 400;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  vertical-align: baseline;
}
.grp th {
  padding-top: var(--s5);
  font-size: var(--t-meta);
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  border-bottom: 1px solid var(--rule-strong);
}
tbody tr:not(.grp):hover { background: var(--ground-raised); }
tbody tr:not(.grp):hover th, tbody tr:not(.grp):hover td { border-bottom-style: solid; border-bottom-color: var(--rule-strong); }
.name { overflow-wrap: anywhere; }
.name a { color: var(--ink); }
.sub { display: block; font-size: var(--t-meta); color: var(--ink-dim); }
.note {
  display: block;
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.refused { color: var(--copper); }
.none { color: var(--ink-dim); }
.commit { font-variant-numeric: tabular-nums; white-space: nowrap; }
.c-state { width: 120px; white-space: nowrap; }
.c-mark { width: 152px; white-space: nowrap; }
@media (max-width: 900px) {
  .c-state, .c-mark { width: auto; }
  /* Column dropping, not squeezing (DESIGN.md): the two least load-bearing leave. */
  .c-drop { display: none; }
}
</style>
