<script setup lang="ts">
// « Aller à… » (surface brief): every project, workspace and brick the
// viewer can read, filtered in place, keyboard first (Ctrl K; no single-key
// shortcut, RGAA 12.10).
// ARIA 1.2 combobox: the list is read once, on first focus, with the
// viewer's own session like every other read.
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { messages } from "../messages";
import { navigate } from "../navigation";

export interface Entry {
  kind: "project" | "workspace" | "brick";
  label: string;
  detail: string;
  href: string;
}

const props = defineProps<{ load: () => Promise<Entry[]> }>();
const c = messages.command;
const MAX = 8;

const input = ref<HTMLInputElement>();
const query = ref("");
const open = ref(false);
const active = ref(0);
const entries = ref<Entry[]>();
let loading: Promise<void> | undefined;

function ensureLoaded(): Promise<void> {
  loading ??= props.load().then(
    (list) => {
      entries.value = list;
    },
    () => {
      entries.value = [];
      loading = undefined; // a failed read is tried again on next focus
    },
  );
  return loading;
}

const results = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (q === "" || entries.value === undefined) {
    return [];
  }
  return entries.value
    .filter((e) => e.label.toLowerCase().includes(q) || e.detail.toLowerCase().includes(q))
    .slice(0, MAX);
});

const expanded = computed(() => open.value && query.value.trim() !== "");

function onFocus(): void {
  open.value = true;
  void ensureLoaded();
}

function onInput(): void {
  open.value = true;
  active.value = 0;
}

function go(entry: Entry | undefined): void {
  if (entry === undefined) {
    return;
  }
  navigate(entry.href);
  query.value = "";
  open.value = false;
  input.value?.blur();
}

function onKey(e: KeyboardEvent): void {
  const n = results.value.length;
  if (e.key === "ArrowDown" && n > 0) {
    e.preventDefault();
    open.value = true;
    active.value = (active.value + 1) % n;
  } else if (e.key === "ArrowUp" && n > 0) {
    e.preventDefault();
    active.value = (active.value - 1 + n) % n;
  } else if (e.key === "Enter") {
    e.preventDefault();
    go(results.value[active.value]);
  } else if (e.key === "Escape") {
    // Focus stays here (RGAA 12.8): Escape only clears and closes.
    query.value = "";
    open.value = false;
  }
}

function onGlobalKey(e: KeyboardEvent): void {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    input.value?.focus();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onGlobalKey);
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onGlobalKey);
});
</script>

<template>
  <div
    class="command"
    role="search"
  >
    <label
      for="command-input"
      class="visually-hidden"
    >{{ c.label }}</label>
    <input
      id="command-input"
      ref="input"
      v-model="query"
      type="text"
      role="combobox"
      autocomplete="off"
      spellcheck="false"
      aria-autocomplete="list"
      aria-keyshortcuts="Control+K"
      aria-controls="command-list"
      :aria-expanded="expanded"
      :aria-activedescendant="expanded && results.length > 0 ? `command-option-${String(active)}` : undefined"
      :placeholder="c.placeholder"
      @focus="onFocus"
      @input="onInput"
      @keydown="onKey"
      @blur="open = false"
    >
    <kbd aria-hidden="true">{{ c.shortcut }}</kbd>
    <p
      v-if="expanded && (entries === undefined || results.length === 0)"
      class="note"
    >
      {{ entries === undefined ? c.loading : c.none }}
    </p>
    <ul
      v-show="expanded && results.length > 0"
      id="command-list"
      role="listbox"
      :aria-label="c.label"
    >
      <li
        v-for="(r, i) in results"
        :id="`command-option-${String(i)}`"
        :key="`${r.kind}:${r.href}`"
        role="option"
        :aria-selected="i === active"
        @mousedown.prevent="go(r)"
        @mousemove="active = i"
      >
        <span class="label">{{ r.label }}</span>
        <span class="detail">{{ r.detail }}</span>
        <span class="kind">{{ c.kind[r.kind] }}</span>
      </li>
    </ul>
    <p
      class="visually-hidden"
      role="status"
    >
      {{ expanded && entries !== undefined ? c.results(results.length) : "" }}
    </p>
  </div>
</template>

<style scoped>
.command { position: relative; flex: 1 1 320px; max-width: 560px; min-width: 0; }
input {
  width: 100%;
  font: inherit;
  font-size: var(--t-row);
  color: var(--ink);
  background: var(--ground);
  border: 1px solid var(--rule-strong);
  border-radius: var(--radius);
  padding: var(--s2) 72px var(--s2) var(--s3);
  caret-color: var(--accent);
}
input::placeholder { color: var(--ink-dim); opacity: 1; }
input:hover { border-color: var(--ink-dim); }
input:focus-visible { outline: 2px solid var(--focus); outline-offset: 0; border-color: var(--ink); }
kbd {
  position: absolute;
  right: var(--s2);
  top: 50%;
  translate: 0 -50%;
  font: inherit;
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  color: var(--ink-dim);
  border: 1px solid var(--rule-soft);
  padding: 0 var(--s1);
  pointer-events: none;
}
ul {
  position: absolute;
  z-index: 10;
  left: 0;
  right: 0;
  top: calc(100% - 1px);
  margin: 0;
  padding: 0;
  list-style: none;
  background: var(--ground);
  border: 1px solid var(--ink);
  max-height: 60vh;
  overflow-y: auto;
}
li {
  display: grid;
  grid-template-columns: minmax(0, auto) minmax(0, 1fr) auto;
  gap: var(--s3);
  align-items: baseline;
  padding: var(--s2) var(--s3);
  border-bottom: 1px dashed var(--rule-soft);
  cursor: pointer;
}
li:last-child { border-bottom: 0; }
li[aria-selected="true"] { background: var(--ink); color: var(--ground); }
li[aria-selected="true"] .detail, li[aria-selected="true"] .kind { color: var(--ground); }
.label { font-size: var(--t-row); overflow-wrap: anywhere; }
.detail { font-size: var(--t-meta); color: var(--ink-dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.kind { font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-dim); }
.note {
  position: absolute;
  z-index: 10;
  left: 0;
  right: 0;
  top: calc(100% - 1px);
  margin: 0;
  padding: var(--s2) var(--s3);
  background: var(--ground);
  border: 1px solid var(--ink);
  color: var(--ink-dim);
}
@media (max-width: 720px) {
  kbd { display: none; }
  input { padding-right: var(--s3); }
  .command { flex-basis: 100%; max-width: none; }
}
</style>
