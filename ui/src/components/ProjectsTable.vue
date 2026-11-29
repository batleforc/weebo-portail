<script setup lang="ts">
// The projects page (RFC 0007 §4.5): one list for one's team, the shares
// (said in words) and the public ones; a refused project keeps its row,
// with its reason where its forges would be.
import { computed } from "vue";
import type { ProjectSummary } from "../client";
import { messages } from "../messages";
import { sortProjects } from "../projects";
import { projectHref } from "../route";
import StateMatrix from "./StateMatrix.vue";

const props = defineProps<{ projects: readonly ProjectSummary[] }>();
const t = messages.projects;
const sorted = computed(() => sortProjects(props.projects));

function stateWord(p: ProjectSummary): string {
  if (p.ready === true) {
    return t.ready;
  }
  return p.ready === false ? t.refused : t.pending;
}
</script>

<template>
  <div class="table-wrap">
    <table>
      <caption>{{ t.caption(projects.length) }}</caption>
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
            class="c-team"
          >
            {{ t.colTeam }}
          </th>
          <th scope="col">
            {{ t.colForges }}
          </th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="p in sorted"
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
              v-if="p.shared"
              class="note"
            >{{ t.shared }}</span>
          </th>
          <td class="c-team">
            {{ p.team ?? t.noTeam }}
          </td>
          <td v-if="p.ready === true">
            {{ p.forges.join(" ") }}
          </td>
          <td
            v-else-if="p.ready === false"
            class="refused"
          >
            {{ t.notConfirmed }}<span lang="en">{{ p.reason }}</span>
          </td>
          <td
            v-else
            class="refused"
          >
            {{ t.pendingNote }}
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; border-collapse: collapse; font-size: var(--t-row); }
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
}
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
.note {
  display: block;
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.refused { color: var(--copper); overflow-wrap: anywhere; }
.c-state { width: 120px; white-space: nowrap; }
.c-team { width: 120px; }
@media (max-width: 900px) {
  .c-state, .c-team { width: auto; }
}
</style>
