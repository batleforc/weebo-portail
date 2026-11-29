<script setup lang="ts">
// The dot grid is the icon system (batlehub-design): inline SVG on a 16px
// grid of 2px squares, never a glyph. Decorative: the control names itself.
defineProps<{ name: "out" | "next" | "lock" }>();

// Each figure as the [x, y] of its 2px cells on the 16px viewBox.
const figures: Record<"out" | "next" | "lock", [number, number][]> = {
  // ↗: a corner and its diagonal
  out: [[6, 3], [8, 3], [10, 3], [12, 3], [12, 5], [12, 7], [12, 9], [10, 5], [8, 7], [6, 9], [4, 11]],
  // →: a shaft and its head
  next: [[2, 7], [4, 7], [6, 7], [8, 7], [10, 7], [12, 7], [10, 5], [8, 3], [10, 9], [8, 11]],
  // a padlock: shackle and body
  lock: [[6, 2], [8, 2], [4, 4], [10, 4], [4, 6], [10, 6], [2, 8], [4, 8], [6, 8], [8, 8], [10, 8], [12, 8], [2, 10], [6, 10], [8, 10], [12, 10], [2, 12], [4, 12], [6, 12], [8, 12], [10, 12], [12, 12]],
};
</script>

<template>
  <svg
    class="dot-icon"
    viewBox="0 0 16 16"
    width="14"
    height="14"
    aria-hidden="true"
    focusable="false"
  ><rect
    v-for="[x, y] in figures[name]"
    :key="`${String(x)}-${String(y)}`"
    :x="x"
    :y="y"
    width="2"
    height="2"
  /></svg>
</template>

<style scoped>
.dot-icon { display: inline-block; vertical-align: -2px; fill: currentColor; shape-rendering: crispEdges; margin-left: var(--s1); }
</style>
