<script setup lang="ts">
import { computed, ref } from "vue";
import type { Brick } from "../client";
import { needsAttention, safeHref, sortBricks } from "../bricks";
import { messages } from "../messages";
import { brickHref } from "../route";
import StateMatrix from "./StateMatrix.vue";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ bricks: readonly Brick[] }>();
const t = messages.bricks;

const sorted = computed(() => sortBricks(props.bricks));
const attention = computed(() => sorted.value.filter(needsAttention));
const quiet = computed(() => sorted.value.filter((b) => !needsAttention(b)));
// The quiet bricks are folded when some need attention (RFC 0007 §4.5).
const showQuiet = ref(false);
const visible = computed(() =>
  showQuiet.value || attention.value.length === 0 ? sorted.value : attention.value,
);
const folded = computed(() => attention.value.length > 0 && quiet.value.length > 0);
</script>

<template>
  <div class="table-wrap">
    <table>
      <caption>{{ t.caption(bricks.length) }}</caption>
      <thead>
        <tr>
          <th
            scope="col"
            class="c-state"
          >
            {{ t.colState }}
          </th>
          <th scope="col">
            {{ t.colBrick }}
          </th>
          <th
            scope="col"
            class="c-word"
          >
            {{ t.colSync }}
          </th>
          <th
            scope="col"
            class="c-word"
          >
            {{ t.colHealth }}
          </th>
          <th
            scope="col"
            class="c-link"
          >
            {{ t.colLink }}
          </th>
        </tr>
      </thead>
      <tbody id="bricks-rows">
        <tr
          v-for="brick in visible"
          :key="brick.name"
        >
          <td class="c-state">
            <StateMatrix
              :kind="needsAttention(brick) ? 'attention' : 'ok'"
              :word="needsAttention(brick) ? t.attention : t.ok"
            />
          </td>
          <th
            scope="row"
            class="name"
          >
            <a :href="brickHref(brick.namespace, brick.name)">{{ brick.title }}</a>
          </th>
          <td
            class="c-word"
            :lang="brick.sync ? 'en' : undefined"
          >
            {{ brick.sync ?? t.unknown }}
          </td>
          <td
            class="c-word"
            :lang="brick.health ? 'en' : undefined"
          >
            {{ brick.health ?? t.unknown }}
          </td>
          <td class="c-link">
            <a
              v-if="safeHref(brick.link)"
              :href="safeHref(brick.link)"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="t.linkLabel(brick.title)"
            >{{ t.linkText }}<DotIcon name="out" /></a>
            <span v-else>{{ t.unknown }}</span>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
  <p
    v-if="folded"
    class="fold"
  >
    <span v-if="!showQuiet">{{ t.hidden(quiet.length) }} <span lang="en">{{ t.quietStates }}</span></span>
    <button
      type="button"
      class="ctl"
      aria-controls="bricks-rows"
      :aria-expanded="showQuiet"
      @click="showQuiet = !showQuiet"
    >
      {{ showQuiet ? t.hide : t.show }}
    </button>
  </p>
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
tbody tr:hover .name { text-decoration: underline; text-decoration-color: var(--rule-strong); }
.name { overflow-wrap: anywhere; }
.c-state { width: 120px; white-space: nowrap; }
.c-word { width: 120px; }
.c-link { width: 104px; white-space: nowrap; }
.fold {
  display: flex;
  gap: var(--s3);
  align-items: baseline;
  color: var(--ink-dim);
  margin: var(--s3) 0 0;
}
@media (max-width: 900px) {
  .c-state, .c-word, .c-link { width: auto; }
}
</style>
