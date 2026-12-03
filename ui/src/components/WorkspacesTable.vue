<script setup lang="ts">
// « Mes workspaces » (RFC 0013 phase 2): one row each, its state, its
// volume, its button to Che; read with the viewer's account. On the home
// page it is bare; as a facet of the catalogue it has the list's tools.
// What needs a gesture is also in « Ce qui bloque ».
import { computed, ref } from "vue";
import type { Workspace, WorkspaceList } from "../client";
import { type SortKey, type StateFilter, listOf } from "../catalogue";
import { messages } from "../messages";
import { workspaceLevel } from "../queue";
import { workspaceHref } from "../route";
import DotIcon from "./DotIcon.vue";
import ListTools from "./ListTools.vue";
import WorkspaceState from "./WorkspaceState.vue";

const props = defineProps<{ list: WorkspaceList; bare?: boolean }>();
const d = messages.dashboard;

const text = ref("");
const state = ref<StateFilter>("all");
const sort = ref<SortKey>("state");

const rows = computed(() =>
  listOf<Workspace>(
    props.list.items,
    { text: text.value, state: state.value, sort: sort.value },
    { words: (w) => [w.name, d.state[w.state], ...(w.repos ?? [])], action: (w) => workspaceLevel(w) !== undefined, name: (w) => w.name, rank: (w) => RANK[workspaceLevel(w) ?? "none"] },
  ),
);
const RANK = { todo: 0, watch: 1, none: 2 } as const;
const caption = computed(() => d.caption(rows.value.length, props.list.items.length));
</script>

<template>
  <p
    v-if="list.items.length === 0"
    class="empty"
  >
    {{ d.empty }}
    <a
      :href="list.cheUrl"
      target="_blank"
      rel="noopener noreferrer"
      :aria-label="d.openCheLabel"
    >{{ d.openChe }}<DotIcon name="out" /></a>
  </p>
  <template v-else>
    <ListTools
      v-if="!bare"
      v-model:text="text"
      v-model:state="state"
      v-model:sort="sort"
      :hint="d.filterHint"
      :said="caption"
      :shown="rows.length"
      :no-match="d.noMatch"
    />
    <div
      v-if="rows.length > 0"
      class="table-wrap"
    >
      <table>
        <caption :class="{ 'visually-hidden': bare }">
          {{ caption }}
        </caption>
        <thead>
          <tr>
            <th
              scope="col"
              class="c-state"
            >
              {{ d.colState }}
            </th>
            <th scope="col">
              {{ d.colWorkspace }}
            </th>
            <th
              scope="col"
              class="c-vol"
            >
              {{ d.colVolume }}
            </th>
            <th
              scope="col"
              class="c-act"
            >
              {{ d.colGesture }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="w in rows"
            :key="w.name"
          >
            <td class="c-state">
              <WorkspaceState :state="w.state" />
            </td>
            <th
              scope="row"
              class="name"
            >
              <a :href="workspaceHref(w.name)">{{ w.name }}</a>
              <span
                v-for="r in w.repos ?? []"
                :key="r"
                class="sub"
              >{{ d.repo }}{{ r }}</span>
            </th>
            <td class="c-vol">
              <template v-if="w.volume">
                <span aria-hidden="true">≈</span><span class="visually-hidden">{{ d.approx }}</span> {{ w.volume.percent }} %
              </template>
              <template v-else-if="w.checks.some((c) => c.name === 'workspace-volume')">
                {{ d.unknown }}
              </template>
            </td>
            <td class="c-act">
              <a
                class="ctl"
                :href="w.open.url"
                target="_blank"
                rel="noopener noreferrer"
                :aria-label="d.openLabel[w.open.kind](w.name)"
              >{{ d.open[w.open.kind] }}<DotIcon name="out" /></a>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </template>
  <p
    v-if="list.truncated"
    class="meta"
  >
    {{ d.truncated }}
  </p>
</template>

<style scoped>
.empty { margin: 0; padding: var(--s3) 0; }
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
  white-space: nowrap;
}
tbody th, tbody td {
  text-align: left;
  font-weight: 400;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  vertical-align: baseline;
}
tbody tr:hover { background: var(--ground-raised); }
.name { overflow-wrap: anywhere; }
.name a { color: var(--ink); }
.sub { display: block; font-size: var(--t-meta); color: var(--ink-dim); }
.c-state { width: 136px; white-space: nowrap; }
.c-vol { width: 96px; white-space: nowrap; font-variant-numeric: tabular-nums; }
.c-act { text-align: right; white-space: nowrap; }
tbody .c-act { text-align: right; }
.c-act .ctl { text-decoration: none; }
@media (max-width: 900px) {
  .c-state, .c-vol { width: auto; }
}
</style>
