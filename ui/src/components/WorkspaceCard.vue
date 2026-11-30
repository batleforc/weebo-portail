<script setup lang="ts">
// One of my workspaces (RFC 0009 §4.5, « détail »): its state and button;
// each diagnostic's sentence **above** the raw text it was found in, never
// in its place; what the hardening wrote and what the devfile asks for;
// the checks and the recent events of its pods. Everything from the cluster
// is text: Vue escapes it (threat T6), no v-html.
import { computed } from "vue";
import type { WorkspaceDetail } from "../client";
import { diagnosticOf, hasPod, phraseOf, volumeWatched } from "../health";
import { formatDate, formatGio, formatQuantity, messages, resourceName } from "../messages";
import { egoHref } from "../route";
import CheckList from "./CheckList.vue";
import ClonePanel from "./ClonePanel.vue";
import WorkspaceState from "./WorkspaceState.vue";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ detail: WorkspaceDetail }>();
const d = messages.dashboard;
const t = messages.workspace;

/** The hardening's verdict, from the `workspace-contract` check. */
const contractText = computed(() => {
  const c = props.detail.workspace.checks.find((x) => x.name === "workspace-contract");
  return c === undefined ? messages.checks.workspace.contractUnknown.text : phraseOf(c).text;
});

function keys(list: readonly string[]): string {
  return list.length > 0 ? list.join(", ") : t.nothing;
}

/** The volumes source is on: the operator's feature (RFC 0009 §4.1). */
const usageOn = computed(() => props.detail.workspace.checks.some((c) => c.name === "workspace-volume"));

/** `stockage 20 Gio / 100 Gio · pods 0 / 20`, or « aucun quota ». */
const quotaText = computed(() => {
  const q = props.detail.quota;
  if (q === undefined || q === null) {
    return t.unknown;
  }
  if (q.length === 0) {
    return t.noQuota;
  }
  return q.map((l) => `${resourceName(l.resource)} ${formatQuantity(l.used)} / ${formatQuantity(l.hard)}`).join(" · ");
});
</script>

<template>
  <p class="back">
    <a href="/">{{ t.back }}</a>
    <!-- RFC 0016: what this workspace runs on, in the graph. -->
    · <a :href="egoHref('workspace', '', detail.workspace.name)">{{ messages.graph.seeGraph }}</a>
  </p>
  <h2 class="pixel name">
    {{ detail.workspace.name }}
  </h2>
  <p class="line">
    <WorkspaceState :state="detail.workspace.state" />
    <span
      v-if="detail.workspace.since"
      class="meta"
    >{{ d.since(formatDate(detail.workspace.since)) }}</span>
    <a
      class="action"
      :href="detail.workspace.open.url"
      target="_blank"
      rel="noopener noreferrer"
      :aria-label="d.openLabel[detail.workspace.open.kind](detail.workspace.name)"
    >{{ d.open[detail.workspace.open.kind] }}<DotIcon name="out" /></a>
  </p>

  <section
    v-if="detail.workspace.diagnostics.length > 0 || detail.workspace.message"
    class="diagnosis"
    aria-labelledby="diagnosis-title"
  >
    <h3 id="diagnosis-title">
      {{ t.diagnostics }}
    </h3>
    <div
      v-for="g in detail.workspace.diagnostics"
      :key="g.name"
      class="diagnostic"
    >
      <p class="sentence">
        <span aria-hidden="true">⚠ </span><span class="visually-hidden">{{ t.problem }} </span><span :lang="diagnosticOf(g.name).known ? undefined : 'en'">{{ diagnosticOf(g.name).text }}</span>
        <span
          v-if="diagnosticOf(g.name).gesture"
          class="gesture"
        >{{ diagnosticOf(g.name).gesture }}</span>
      </p>
      <template v-if="g.source === 'event'">
        <p
          :id="`raw-${g.name}`"
          class="meta"
        >
          {{ t.rawEvent }}
        </p>
        <pre
          tabindex="0"
          lang="en"
          role="region"
          :aria-labelledby="`raw-${g.name}`"
        >{{ g.raw }}</pre>
      </template>
    </div>
    <template v-if="detail.workspace.message">
      <p
        id="raw-message"
        class="meta"
      >
        {{ t.rawMessage }}
      </p>
      <pre
        tabindex="0"
        lang="en"
        role="region"
        aria-labelledby="raw-message"
      >{{ detail.workspace.message }}</pre>
    </template>
  </section>

  <ClonePanel
    v-if="hasPod(detail.workspace)"
    :name="detail.workspace.name"
    :emphasised="volumeWatched(detail.workspace)"
  />

  <section aria-labelledby="facts-title">
    <h3 id="facts-title">
      {{ t.facts }}
    </h3>
    <dl class="facts">
      <div>
        <dt>{{ t.contract }}</dt>
        <dd>
          {{ contractText }}<template v-if="detail.contractReason">
            {{ t.contractReasonLabel }} <span lang="en">{{ detail.contractReason }}</span>)
          </template>
        </dd>
      </div>
      <div>
        <dt>{{ t.image }}</dt>
        <dd
          :lang="detail.imageRewrite ? 'en' : undefined"
          class="raw"
        >
          {{ detail.imageRewrite ?? t.imageNone }}
        </dd>
      </div>
      <div>
        <dt>{{ t.dwocPin }}</dt>
        <dd
          :lang="detail.dwocPin ? 'en' : undefined"
          class="raw"
        >
          {{ detail.dwocPin ?? t.none }}
        </dd>
      </div>
      <div v-if="usageOn">
        <dt>{{ t.volume }}</dt>
        <dd v-if="detail.workspace.volume">
          <span aria-hidden="true">≈</span><span class="visually-hidden">{{ d.approx }}</span> {{ detail.workspace.volume.percent }} % {{ t.volumeOf(formatGio(detail.workspace.volume.size)) }}
        </dd>
        <dd v-else>
          {{ t.unknown }}
        </dd>
      </div>
      <div v-if="usageOn">
        <dt>{{ t.quota }}</dt>
        <dd>{{ quotaText }}</dd>
      </div>
      <div>
        <dt>{{ t.requested }}</dt>
        <dd>
          <ul class="asked">
            <li>{{ t.networkProfiles }} : {{ keys(detail.requested.networkProfiles) }}</li>
            <li>{{ t.teamTools }} : {{ keys(detail.requested.teamTools) }}</li>
            <li>{{ t.endpointAccess }} : {{ keys(detail.requested.endpointAccess) }}</li>
          </ul>
          <span class="note">{{ t.requestedNote }}</span>
        </dd>
      </div>
    </dl>
  </section>

  <section aria-labelledby="wchecks-title">
    <h3 id="wchecks-title">
      {{ t.checks }}
    </h3>
    <CheckList :checks="detail.workspace.checks" />
  </section>

  <section aria-labelledby="events-title">
    <h3 id="events-title">
      {{ t.events }}
    </h3>
    <p v-if="detail.events.length === 0">
      {{ t.noEvents }}
    </p>
    <ul
      v-else
      class="events"
    >
      <li
        v-for="(e, i) in detail.events"
        :key="i"
      >
        <span
          v-if="e.at"
          class="meta"
        >{{ formatDate(e.at) }}</span>
        <code lang="en">{{ e.reason }}</code>
        <span
          class="raw"
          lang="en"
        >{{ e.message }}</span>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.back { margin: 0 0 var(--s3); }
.name { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); overflow-wrap: anywhere; }
.line { display: flex; flex-wrap: wrap; align-items: center; gap: var(--s3); margin: 0 0 var(--s5); }
h3 { font-size: var(--t-row); font-weight: 700; margin: var(--s5) 0 var(--s2); }
.diagnosis { border-top: 1px solid var(--copper); padding-top: var(--s2); }
.sentence { margin: 0 0 var(--s2); color: var(--copper); }
.gesture { display: block; color: var(--ink); }
pre {
  margin: 0 0 var(--s3);
  padding: var(--s3);
  border: 1px solid var(--rule-strong);
  overflow-x: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-size: var(--t-meta);
}
.facts { margin: 0; }
.facts div {
  display: grid;
  grid-template-columns: 14rem minmax(0, 1fr);
  gap: var(--s3);
  padding: var(--s2) 0;
  border-bottom: 1px dashed var(--rule-soft);
}
.facts dt { color: var(--ink-dim); }
.facts dd { margin: 0; }
.raw { overflow-wrap: anywhere; }
.asked { list-style: none; margin: 0; padding: 0; }
.note { display: block; color: var(--ink-dim); font-size: var(--t-meta); }
.events { list-style: none; margin: 0; padding: 0; }
.events li {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s3);
  align-items: baseline;
  padding: var(--s2) 0;
  border-bottom: 1px dashed var(--rule-soft);
}
@media (max-width: 600px) {
  .facts div { grid-template-columns: minmax(0, 1fr); gap: var(--s1); }
}
</style>
