<script setup lang="ts">
// The Exploitation tab of a project or a brick (RFC 0008 phase 5, RFC
// 0018): the links of its tools, built by the operator from its
// configuration and never called by it; each tool applies its own rights.
// Absent `operations`: the apiserver refused the tab, its text stays. The
// team's contact (a project's only) is carried by the Component, so it is
// shown even then.
import { computed } from "vue";
import type { OperationsLinkView, ProjectOperations } from "../client";
import { contactOf, safeHref } from "../bricks";
import { formatDate, messages } from "../messages";
import { shortCommit } from "../projects";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{
  operations: ProjectOperations | null | undefined;
  name: string;
  /** A project's team and its contact; absent for a brick (RFC 0018 decision 8). */
  team?: string | null | undefined;
  contact?: string | null | undefined;
  /** A project's runbook (RFC 0018 §4.2), and whether its check asks for one. */
  runbook?: string | null | undefined;
  runbookMissing?: boolean;
}>();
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

const runbookHref = computed(() => safeHref(props.runbook));
const a = t.alerts;

/** RFC 0019 §4.5: absent when the feature is off (nothing known of any source). */
const alerts = computed(() => {
  const o = props.operations;
  if (o == null || (o.alerts.length === 0 && o.alertSources.length === 0 && o.alertConditions.length === 0)) {
    return undefined;
  }
  const silent = new Set(o.alertConditions.map((c) => c.source));
  // « Aucune alerte » only when every source was read lately and none is silent.
  const unread = [...new Set([...o.alertSources.filter((s) => !s.fresh || silent.has(s.id)).map((s) => s.id), ...silent])];
  return { list: o.alerts, unread, truncated: o.alertsTruncated, unmatched: o.alertsUnmatched, conditions: o.alertConditions, sources: o.alertSources };
});
const contact = computed(() => (props.contact == null ? undefined : contactOf(props.contact)));
const ch = t.changes;

/** RFC 0017 §4.5: absent when nothing was read (feature off, or no deployed commit). */
const changes = computed(() => {
  const o = props.operations;
  if (o == null || (o.changes.length === 0 && o.changeConditions.length === 0)) {
    return undefined;
  }
  return {
    list: o.changes.map((c) => ({
      ...c,
      short: shortCommit(c.commit) ?? c.commit,
      // Path 1 keeps its link though nothing is pending; path 2 shows it when something is.
      compare: c.via === "commit" || c.pending.length > 0 ? safeHref(c.compareUrl) : undefined,
    })),
    conditions: o.changeConditions,
  };
});
</script>

<template>
  <!-- Its region is the card's section (RFC 0013 phase 3), named by this h3. -->
  <div>
    <h3 id="operations-title">
      {{ t.title }}
    </h3>
    <div
      v-if="alerts"
      class="alerts"
    >
      <p class="head">
        <strong v-if="alerts.list.length > 0">{{ a.title(alerts.list.length) }}{{ alerts.truncated > 0 ? a.more(alerts.truncated) : "" }}</strong>
        <strong v-else-if="alerts.unread.length > 0">{{ a.unread(alerts.unread) }}</strong>
        <strong v-else>{{ a.none }}</strong>
        <span
          v-if="alerts.sources.length > 0"
          class="meta"
        >{{ alerts.sources.map((s) => a.readAt(s.id, formatDate(s.readAt))).join(" · ") }}</span>
      </p>
      <ul v-if="alerts.list.length > 0">
        <li
          v-for="al in alerts.list"
          :key="`${al.source}/${al.name}`"
        >
          <span class="sev">{{ a.severity[al.severity] }}</span>
          <span class="name">{{ al.name }}</span>
          <span class="meta">{{ a.since(formatDate(al.since)) }}</span>
          <a
            v-if="safeHref(al.link)"
            :href="safeHref(al.link)"
            target="_blank"
            rel="noopener noreferrer"
            :aria-label="a.openLabel(al.name, al.source)"
          >{{ a.open(al.name, al.source) }}<DotIcon name="out" /></a>
          <span
            v-else
            class="meta"
          >{{ a.noLink(al.source) }}</span>
          <span
            v-if="al.stale"
            class="stale"
          >{{ a.stale }}</span>
        </li>
      </ul>
      <p
        v-for="c in alerts.conditions"
        :key="c.source"
        class="refused"
      >
        {{ c.reason === "SecretUnreadable" ? a.secretUnreadable(c.source) : a.unreachable(c.source, formatDate(c.since ?? "")) }}
      </p>
      <p
        v-if="alerts.unmatched > 0"
        class="meta"
      >
        {{ a.unmatched(alerts.unmatched) }}
      </p>
    </div>
    <section
      v-if="changes"
      class="changes"
      aria-labelledby="changes-title"
    >
      <h4 id="changes-title">
        {{ ch.title }}
      </h4>
      <!-- RGAA 9.3: a list of changes, each with its list of pending sections. -->
      <ul class="list">
        <li
          v-for="c in changes.list"
          :key="c.commit"
          class="change"
        >
          <p class="meta">
            {{ ch.applications(c.applications) }}
          </p>
          <template v-if="c.deployed">
            <p class="head">
              <strong>{{ c.via === "commit" ? ch.contains(c.deployed.title, c.short) : ch.deployed(c.deployed.title) }}</strong>
              <span
                v-if="c.source === 'release'"
                class="meta"
              >{{ ` ${ch.release}` }}</span>
            </p>
            <p class="body">
              {{ c.deployed.body }}
            </p>
          </template>
          <p v-else-if="c.source == null">
            {{ ch.none(c.short) }}
          </p>
          <template v-if="c.pending.length > 0">
            <p class="head">
              <strong>{{ ch.pending(c.pending.length, c.pendingTruncated) }}</strong>
            </p>
            <ul class="list">
              <li
                v-for="(p, i) in c.pending"
                :key="`${String(i)}-${p.title}`"
                class="pending"
              >
                <p class="title">
                  {{ p.title }}
                </p>
                <p class="body">
                  {{ p.body }}
                </p>
              </li>
            </ul>
          </template>
          <p
            v-else-if="c.via === 'commit' && c.source === 'changelog'"
            class="meta"
          >
            {{ ch.nothingPending }}
          </p>
          <p
            v-if="c.source === 'changelog'"
            class="meta"
          >
            {{ ch.readIn }}
          </p>
          <p v-if="c.compare !== undefined && c.trackedRef">
            <a
              :href="c.compare"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="ch.compareLabel(c.short, c.trackedRef)"
            >{{ ch.compare(c.short, c.trackedRef) }}<DotIcon name="out" /></a>
          </p>
        </li>
      </ul>
      <p
        v-for="(k, i) in changes.conditions"
        :key="`${String(i)}-${k.message}`"
        class="refused"
      >
        {{ ch.unreadable(k.message) }}
      </p>
    </section>
    <p
      v-if="operations != null && runbookHref !== undefined"
      class="runbook"
    >
      <a
        :href="runbookHref"
        target="_blank"
        rel="noopener noreferrer"
        :aria-label="t.runbookLabel(name)"
      >{{ t.runbook }}<DotIcon name="out" /></a>
    </p>
    <p
      v-else-if="operations != null && runbookMissing === true"
      class="runbook"
    >
      {{ t.runbookMissing }}
    </p>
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
    <template v-if="team != null">
      <p v-if="contact === undefined">
        {{ t.contactNone(team) }}
      </p>
      <p v-else-if="contact.href !== undefined">
        {{ t.contact(team) }} :
        <a
          :href="contact.href"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="t.contactLabel(team, contact.text)"
        >{{ contact.text }}<DotIcon name="out" /></a>
      </p>
      <p v-else>
        {{ t.contact(team) }} : {{ contact.text }}
      </p>
    </template>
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
.alerts { margin: 0 0 var(--s3); }
.alerts .head { display: flex; flex-wrap: wrap; justify-content: space-between; gap: var(--s3); margin: 0 0 var(--s2); }
.alerts ul { list-style: none; margin: 0; padding: 0; }
.alerts li {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s2) var(--s4);
  padding: var(--s2) 0;
  border-bottom: 1px dashed var(--rule-soft);
  overflow-wrap: anywhere;
}
.alerts .sev { min-width: 16ch; }
.alerts .stale { color: var(--copper); }
.changes { margin: 0 0 var(--s3); }
.changes h4 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: 0 0 var(--s2);
}
.changes .change {
  padding: var(--s2) 0;
  border-bottom: 1px dashed var(--rule-soft);
  overflow-wrap: anywhere;
}
.changes p { margin: 0 0 var(--s2); }
.changes .list { list-style: none; margin: 0; padding: 0; }
.changes .pending { padding-left: var(--s4); }
.changes .title { margin-bottom: var(--s1); }
/* Text as written, its lines kept: never markup (RFC 0017 T1). */
.changes .body { white-space: pre-wrap; }
</style>
