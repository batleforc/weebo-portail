<script setup lang="ts">
// A workspace's state in pattern, word and hue (DESIGN.md, Three Channel):
// running is resolved (fine, ink), failed is attention (coarse, copper);
// the others are words only, like « Inconnu » in a check.
import type { WorkspaceState } from "../client";
import { messages } from "../messages";
import StateMatrix from "./StateMatrix.vue";

defineProps<{ state: WorkspaceState }>();
const words = messages.dashboard.state;
</script>

<template>
  <StateMatrix
    v-if="state === 'running'"
    kind="ok"
    :word="words.running"
  />
  <StateMatrix
    v-else-if="state === 'failed'"
    kind="attention"
    :word="words.failed"
  />
  <span
    v-else
    class="word"
  >{{ words[state] }}</span>
</template>

<style scoped>
.word {
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
</style>
