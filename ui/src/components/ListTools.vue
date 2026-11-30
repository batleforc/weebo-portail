<script setup lang="ts">
// The tools above a catalogue list (RFC 0013 §4.2): a text filter, the
// state (Tous, À traiter, Sains) and the sort; then a sentence and « Effacer
// le filtre » when nothing matches. Projects, bricks and workspaces share
// them; each list says itself what its text and its states compare.
import { nextTick, ref } from "vue";
import type { SortKey, StateFilter } from "../catalogue";
import { messages } from "../messages";

defineProps<{
  /** What the filter compares, said under the field. */
  hint: string;
  /** The list's caption, said again to a screen reader on each change. */
  said: string;
  /** Rows left after the filter: none shows `noMatch`. */
  shown: number;
  noMatch: string;
}>();
const text = defineModel<string>("text", { required: true });
const state = defineModel<StateFilter>("state", { required: true });
const sort = defineModel<SortKey>("sort", { required: true });
const t = messages.tools;
const STATES: readonly StateFilter[] = ["all", "action", "ok"];
const input = ref<HTMLInputElement>();

/** The button goes with the panel: the focus goes back to the field (RGAA 12.8). */
function clear(): void {
  text.value = "";
  state.value = "all";
  void nextTick(() => input.value?.focus());
}
</script>

<template>
  <div class="bar">
    <label class="find">
      <span class="meta">{{ t.filter }}<span class="visually-hidden"> ({{ hint }})</span></span>
      <input
        ref="input"
        v-model="text"
        type="search"
        autocomplete="off"
        spellcheck="false"
        :placeholder="hint"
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
    {{ shown === 0 ? noMatch : said }}
  </p>
  <div
    v-if="shown === 0"
    class="panel"
  >
    <p>{{ noMatch }}</p>
    <button
      type="button"
      class="ctl"
      @click="clear"
    >
      {{ t.clear }}
    </button>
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
</style>
