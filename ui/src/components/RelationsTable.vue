<script setup lang="ts">
// The Tableau view of both graph pages (RFC 0014 §4.5, RFC 0015 §4.2): one
// row per relation, with the catalogue's list tools; the complete
// representation, readable without the drawing.
import { computed, ref } from "vue";
import { type SortKey, type StateFilter, listOf } from "../catalogue";
import { KIND, type Row, relationWord, rowAction, rowRank, stateWord } from "../graph";
import { messages } from "../messages";
import ListTools from "./ListTools.vue";
import StateMatrix from "./StateMatrix.vue";

const props = defineProps<{ rows: readonly Row[] }>();
const t = messages.graph;

const text = ref("");
const state = ref<StateFilter>("all");
const sort = ref<SortKey>("state");
const target = (r: Row): string => r.to?.label ?? (r.edge.target.kind === "unresolved" ? r.edge.target.written : "");
const shown = computed(() =>
  listOf(props.rows, { text: text.value, state: state.value, sort: sort.value }, {
    words: (r) => [r.from.label, relationWord(r.edge), target(r)],
    action: rowAction,
    name: (r) => r.from.label,
    rank: rowRank,
  }),
);
const unresolved = computed(() => props.rows.filter((r) => r.to === undefined).length);
const caption = computed(() => t.caption(shown.value.length, props.rows.length, unresolved.value, sort.value === "state"));
</script>

<template>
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

<style scoped>
.off { color: var(--copper); }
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
