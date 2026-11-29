<script setup lang="ts">
// « Mes workspaces », the first block of the home page (RFC 0009 §4.5): one
// line per workspace, its state in words, since when, its button to Che;
// under it, the diagnostic's sentence and what is to do or to watch, and
// its volume's filling (« environ », RFC 0009 §4.2), or « inconnu »;
// nothing when the volumes source is off (no `workspace-volume` check);
// « Vérifier le clone » on every workspace that has a pod.
import type { WorkspaceList } from "../client";
import { diagnosticOf, hasPod, phraseOf, sortChecks, volumeWatched } from "../health";
import { formatDate, messages } from "../messages";
import { workspaceHref } from "../route";
import ClonePanel from "./ClonePanel.vue";
import WorkspaceState from "./WorkspaceState.vue";

defineProps<{ list: WorkspaceList }>();
const d = messages.dashboard;
const v = messages.checks.value;
</script>

<template>
  <section aria-labelledby="workspaces-title">
    <h2
      id="workspaces-title"
      class="pixel heading"
    >
      {{ d.workspaces }}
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
      >{{ d.openChe }}<span aria-hidden="true"> ↗</span></a>
    </p>
    <template v-else>
      <p class="meta">
        {{ d.caption(list.items.length) }}
      </p>
      <ul class="rows">
        <li
          v-for="w in list.items"
          :key="w.name"
        >
          <div class="line">
            <a
              class="name"
              :href="workspaceHref(w.name)"
            >{{ w.name }}</a>
            <WorkspaceState :state="w.state" />
            <span
              v-if="w.since"
              class="meta"
            >{{ d.since(formatDate(w.since)) }}</span>
            <span
              v-if="w.volume"
              class="meta"
            >{{ d.volume }} <span aria-hidden="true">≈</span><span class="visually-hidden">{{ d.approx }}</span> {{ w.volume.percent }} %</span>
            <span
              v-else-if="w.checks.some((c) => c.name === 'workspace-volume')"
              class="meta"
            >{{ d.volumeUnknown }}</span>
            <a
              class="ctl open"
              :href="w.open.url"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="d.openLabel[w.open.kind](w.name)"
            >{{ d.open[w.open.kind] }}<span aria-hidden="true"> ↗</span></a>
          </div>
          <p
            v-for="g in w.diagnostics"
            :key="g.name"
            class="note"
          >
            <span aria-hidden="true">⚠ </span><span class="visually-hidden">{{ messages.workspace.problem }} </span><span :lang="diagnosticOf(g.name).known ? undefined : 'en'">{{ diagnosticOf(g.name).text }}</span>
          </p>
          <p
            v-for="c in sortChecks(w.checks).filter((c) => c.value === 'todo' || c.value === 'watch')"
            :key="c.name"
            class="note"
          >
            {{ v[c.value] }} : {{ phraseOf(c).text }}
          </p>
          <ClonePanel
            v-if="hasPod(w)"
            :name="w.name"
            :emphasised="volumeWatched(w)"
          />
        </li>
      </ul>
      <p
        v-if="list.truncated"
        class="meta"
      >
        {{ d.truncated }}
      </p>
    </template>
  </section>
</template>

<style scoped>
.heading { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); }
.empty { margin: 0; }
.rows { list-style: none; margin: 0; padding: 0; }
.rows li { padding: var(--s3) 0; border-bottom: 1px dashed var(--rule-soft); }
.line { display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--s3); }
.name { font-weight: 700; overflow-wrap: anywhere; }
.open { margin-left: auto; text-decoration: none; }
.note { margin: var(--s1) 0 0; color: var(--copper); overflow-wrap: anywhere; }
</style>
