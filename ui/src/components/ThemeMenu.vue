<script setup lang="ts">
// The theme preference (batlehub-design « Preferences »): a trigger, and a
// popover holding a three-state segmented group, System | Clair | Sombre.
// Escape closes it and gives the focus back to the trigger; a click outside
// closes it; the change is said through a status region.
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { messages } from "../messages";
import { LIGHT, type ThemePref, applyTheme, setTheme, storedTheme, systemTheme } from "../theme";

const t = messages.theme;
const PREFS: readonly ThemePref[] = ["system", "light", "dark"];

const pref = ref<ThemePref>(storedTheme());
const resolved = ref(systemTheme());
const open = ref(false);
const said = ref("");
const root = ref<HTMLElement>();
const trigger = ref<HTMLButtonElement>();
const first = ref<HTMLButtonElement[]>([]);

const note = computed(() => (pref.value === "system" ? t.note(t.names[resolved.value]) : ""));

async function toggle(): Promise<void> {
  open.value = !open.value;
  if (open.value) {
    await nextTick();
    first.value[0]?.focus();
  }
}

function close(focusTrigger: boolean): void {
  open.value = false;
  if (focusTrigger) {
    trigger.value?.focus();
  }
}

function choose(p: ThemePref): void {
  pref.value = p;
  setTheme(p);
  resolved.value = systemTheme();
  said.value = t.said(t.names[p]);
}

function onKey(e: KeyboardEvent): void {
  if (e.key === "Escape" && open.value) {
    e.preventDefault();
    close(true);
  }
}

function onOutside(e: MouseEvent): void {
  if (open.value && e.target instanceof Node && !root.value?.contains(e.target)) {
    close(false);
  }
}

/** The system flipped: re-resolved only while the preference is System. */
function onSystem(): void {
  resolved.value = systemTheme();
  if (pref.value === "system") {
    applyTheme("system");
  }
}
onMounted(() => {
  matchMedia(LIGHT).addEventListener("change", onSystem);
  document.addEventListener("click", onOutside);
});
onBeforeUnmount(() => {
  matchMedia(LIGHT).removeEventListener("change", onSystem);
  document.removeEventListener("click", onOutside);
});
</script>

<template>
  <div
    ref="root"
    class="theme"
    @keydown="onKey"
  >
    <button
      ref="trigger"
      type="button"
      class="ctl"
      aria-controls="theme-pop"
      :aria-expanded="open"
      @click="toggle"
    >
      {{ t.trigger }}
    </button>
    <div
      v-show="open"
      id="theme-pop"
      class="pop"
    >
      <p
        id="theme-label"
        class="label"
      >
        {{ t.label }}
      </p>
      <div
        role="group"
        aria-labelledby="theme-label"
        class="segmented"
      >
        <button
          v-for="p in PREFS"
          ref="first"
          :key="p"
          type="button"
          :aria-pressed="pref === p"
          @click="choose(p)"
        >
          {{ t.names[p] }}
        </button>
      </div>
      <p
        v-if="note"
        class="note"
      >
        {{ note }}
      </p>
    </div>
    <p
      role="status"
      class="visually-hidden"
    >
      {{ said }}
    </p>
  </div>
</template>

<style scoped>
.theme { position: relative; flex: none; }
.pop {
  position: absolute;
  right: 0;
  top: calc(100% + var(--s2));
  z-index: 10;
  width: 264px;
  max-width: calc(100vw - 2 * var(--s4));
  padding: var(--s4);
  background: var(--ground-sunk);
  border: 1px solid var(--rule-strong);
}
.label {
  margin: 0 0 var(--s2);
  font-size: var(--t-meta);
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.segmented { display: flex; border: 1px solid var(--rule-strong); }
.segmented button {
  flex: 1;
  padding: var(--s2) var(--s1);
  background: transparent;
  border: 0;
  border-right: 1px solid var(--rule-strong);
  font: inherit;
  font-size: var(--t-meta);
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--ink-dim);
  cursor: pointer;
}
.segmented button:last-child { border-right: 0; }
.segmented button:hover { color: var(--ink); }
.segmented button[aria-pressed="true"] { background: var(--ink); color: var(--ground); font-weight: 700; }
.note { margin: var(--s2) 0 0; font-size: var(--t-meta); color: var(--ink-dim); }
</style>
