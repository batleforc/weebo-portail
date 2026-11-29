<script setup lang="ts">
// Resolution as state (DESIGN.md): pattern, word and hue together.
// ok: fine 3×3, all lit, ink. stale: fine 3×3, 8 of 9, copper.
// attention: coarse 2×2, 3 of 4, crimson.
import { computed } from "vue";

const props = defineProps<{ kind: "ok" | "stale" | "attention"; word: string }>();

const cells = computed(() => {
  switch (props.kind) {
    case "ok":
      return { size: 3, lit: [0, 1, 2, 3, 4, 5, 6, 7, 8] };
    case "stale":
      return { size: 3, lit: [0, 1, 2, 3, 5, 6, 7, 8] };
    case "attention":
      return { size: 2, lit: [0, 1, 2] };
  }
});
</script>

<template>
  <span
    class="state"
    :class="kind"
  >
    <span
      class="matrix"
      :class="cells.size === 3 ? 'fine' : 'coarse'"
      aria-hidden="true"
    >
      <span
        v-for="i in cells.size * cells.size"
        :key="i"
        class="cell"
        :class="{ lit: cells.lit.includes(i - 1) }"
      />
    </span>
    <span class="word">{{ word }}</span>
  </span>
</template>

<style scoped>
.state {
  display: inline-flex;
  align-items: center;
  gap: var(--s2);
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
}
.ok { color: var(--ink); }
.stale { color: var(--copper); }
/* À faire is `blocked`, one of crimson's four jobs (One Synthetic Rule). */
.attention { color: var(--accent); }
.matrix { display: inline-grid; gap: 1px; }
.fine { grid-template-columns: repeat(3, 5px); grid-auto-rows: 5px; }
.coarse { grid-template-columns: repeat(2, 8px); grid-auto-rows: 8px; }
.cell { background: currentColor; opacity: 0.18; }
.cell.lit { opacity: 1; }
</style>
