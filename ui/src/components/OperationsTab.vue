<script setup lang="ts">
// The Exploitation tab of a project or a brick (RFC 0008 phase 5, RFC
// 0018): the links of its tools, built by the operator from its
// configuration and never called by it; each tool applies its own rights.
// Absent `operations`: the apiserver refused the tab, its text stays.
import { computed } from "vue";
import type { OperationsLinkView, ProjectOperations } from "../client";
import { safeHref } from "../bricks";
import { messages } from "../messages";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ operations: ProjectOperations | null | undefined; name: string }>();
const t = messages.operations;

/** `https://` links only; an operator of before RFC 0018 gives `dashboardUrl` alone. */
const links = computed((): OperationsLinkView[] => {
  const o = props.operations;
  if (o == null) {
    return [];
  }
  const kept = o.links.filter((l) => safeHref(l.url) !== undefined);
  const old = safeHref(o.dashboardUrl);
  return kept.length === 0 && old !== undefined ? [{ title: t.legacyTitle, url: old }] : kept;
});
</script>

<template>
  <!-- Its region is the card's section (RFC 0013 phase 3), named by this h3. -->
  <div>
    <h3 id="operations-title">
      {{ t.title }}
    </h3>
    <p
      v-if="operations == null"
      class="refused"
    >
      {{ messages.project.reserved }}
    </p>
    <template v-else-if="links.length > 0">
      <ul class="links">
        <li
          v-for="l in links"
          :key="l.title"
        >
          <a
            :href="l.url"
            target="_blank"
            rel="noopener noreferrer"
            :aria-label="t.linkLabel(l.title, name)"
          >{{ l.title }}<DotIcon name="out" /></a>
        </li>
      </ul>
      <p class="meta">
        {{ t.note }}
      </p>
    </template>
    <p v-else>
      {{ t.linksNone }}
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
.links {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s2) var(--s5);
  list-style: none;
  margin: 0;
  padding: 0;
}
.refused { color: var(--copper); }
</style>
