<script setup lang="ts">
// The Exploitation tab of a project or a brick (RFC 0008 phase 5): a link
// to its supervision in ClickStack, built by the operator and never called
// by it; ClickStack applies its own rights.
import type { ProjectOperations } from "../client";
import { safeHref } from "../bricks";
import { messages } from "../messages";
import DotIcon from "./DotIcon.vue";

defineProps<{ operations: ProjectOperations; name: string }>();
const t = messages.operations;
</script>

<template>
  <!-- Its region is the card's section (RFC 0013 phase 3), named by this h3. -->
  <div>
    <h3 id="operations-title">
      {{ t.title }}
    </h3>
    <template v-if="safeHref(operations.dashboardUrl)">
      <p>
        <a
          :href="safeHref(operations.dashboardUrl)"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="t.linkLabel(name)"
        >{{ t.link }}<DotIcon name="out" /></a>
      </p>
      <p class="meta">
        {{ t.note }}
      </p>
    </template>
    <p v-else>
      {{ t.none }}
    </p>
  </div>
</template>

<style scoped>
h3 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: var(--s5) 0 var(--s2);
}
</style>
