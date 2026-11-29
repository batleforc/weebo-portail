<script setup lang="ts">
// « Mes workspaces » in the home page's rail (surface brief): one compact
// line each, its state, its volume, its button to Che. What needs a gesture
// is in the queue; this is the inventory, read with the viewer's account.
import type { WorkspaceList } from "../client";
import { messages } from "../messages";
import { workspaceHref } from "../route";
import WorkspaceState from "./WorkspaceState.vue";
import DotIcon from "./DotIcon.vue";

defineProps<{ list: WorkspaceList }>();
const d = messages.dashboard;
</script>

<template>
  <section aria-labelledby="workspaces-title">
    <h2
      id="workspaces-title"
      class="heading"
    >
      <span class="pixel">{{ d.workspaces }}</span><span class="count"><span class="visually-hidden">, </span>{{ list.items.length }}</span>
    </h2>
    <p
      v-if="list.items.length === 0"
      class="empty"
    >
      {{ d.empty }}
      <a
        :href="list.cheUrl"
        target="_blank"
        rel="noopener noreferrer"
        :aria-label="d.openCheLabel"
      >{{ d.openChe }}<DotIcon name="out" /></a>
    </p>
    <ul
      v-else
      class="rows"
    >
      <li
        v-for="w in list.items"
        :key="w.name"
      >
        <div class="who">
          <a
            class="name"
            :href="workspaceHref(w.name)"
          >{{ w.name }}</a>
          <span class="facts">
            <WorkspaceState :state="w.state" />
            <span
              v-if="w.volume"
              class="meta"
            >{{ d.volume }} <span aria-hidden="true">≈</span><span class="visually-hidden">{{ d.approx }}</span> {{ w.volume.percent }} %</span>
            <span
              v-else-if="w.checks.some((c) => c.name === 'workspace-volume')"
              class="meta"
            >{{ d.volumeUnknown }}</span>
          </span>
        </div>
        <a
          class="ctl open"
          :href="w.open.url"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="d.openLabel[w.open.kind](w.name)"
        >{{ d.open[w.open.kind] }}<DotIcon name="out" /></a>
      </li>
    </ul>
    <p
      v-if="list.truncated"
      class="meta"
    >
      {{ d.truncated }}
    </p>
  </section>
</template>

<style scoped>
.heading {
  display: flex;
  justify-content: space-between;
  align-items: baseline;
  margin: 0;
  padding: var(--s5) 0 var(--s2);
  border-bottom: 1px solid var(--rule-strong);
  font-size: var(--t-px-sm);
  font-weight: 400;
}
.count { font-family: var(--face-text); font-size: var(--t-row); color: var(--ink-dim); }
.empty { margin: 0; padding: var(--s3) 0; }
.rows { list-style: none; margin: 0; padding: 0; }
.rows li {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: var(--s3);
  padding: var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
}
.who { display: flex; flex-direction: column; gap: var(--s1); min-width: 0; }
.name { font-size: var(--t-row); overflow-wrap: anywhere; }
.facts { display: flex; flex-wrap: wrap; gap: var(--s3); align-items: center; }
.facts .meta { margin: 0; }
.open { text-decoration: none; white-space: nowrap; flex: none; }
</style>
