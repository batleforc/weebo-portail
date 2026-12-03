<script setup lang="ts">
// The « Du jour » band (surface brief): the admin's message of the day, one
// ink strip under the header, signed by its author. Absent when there is
// no message.
import { messages } from "../messages";

defineProps<{ message: string; by?: string | null | undefined }>();
</script>

<template>
  <aside
    class="band"
    :aria-label="messages.daily.band"
  >
    <span
      class="pixel tag"
      aria-hidden="true"
    >{{ messages.daily.band }}</span>
    <p>{{ message }}</p>
    <span
      v-if="by"
      class="by"
    >{{ messages.daily.by(by) }}</span>
  </aside>
</template>

<style scoped>
.band {
  display: flex;
  align-items: baseline;
  gap: var(--s4);
  padding: var(--s3) var(--s5);
  background: var(--ink);
  color: var(--ground);
}
.tag { font-size: var(--t-px-sm); flex: none; }
.by { margin-left: auto; flex: none; font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; }
p { margin: 0; font-size: var(--t-row); max-width: 110ch; overflow-wrap: anywhere; }
/* Dark: the ink pole is the page's brightest surface; a raised strip instead. */
:root[data-theme="dark"] .band { background: var(--ground-raised); color: var(--ink); border-bottom: 1px solid var(--rule-strong); }
/* Without the theme script: the system's answer. */
@media not (prefers-color-scheme: light) {
  :root:not([data-theme]) .band { background: var(--ground-raised); color: var(--ink); border-bottom: 1px solid var(--rule-strong); }
}
@media (max-width: 900px) {
  .band { padding: var(--s3) var(--s4); flex-direction: column; gap: var(--s1); }
}
</style>
