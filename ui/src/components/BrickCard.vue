<script setup lang="ts">
// The card of a brick (RFC 0008 §4.5, correction V7): the same card as a
// project, reduced to the tabs it has. Déploiement always; Build only when
// the apiserver let the viewer read it (its owner, decision R5); likewise
// Exploitation (RFC 0008 phase 5).
import type { BrickDetail } from "../client";
import { safeHref } from "../bricks";
import { messages } from "../messages";
import { brickHref, type BrickTab } from "../route";
import BuildTab from "./BuildTab.vue";
import OperationsTab from "./OperationsTab.vue";
import DotIcon from "./DotIcon.vue";

defineProps<{ detail: BrickDetail; tab: BrickTab }>();
const t = messages.brick;

function tabsOf(d: BrickDetail): BrickTab[] {
  const all: [BrickTab, boolean][] = [
    ["deploiement", true],
    ["build", d.build != null],
    ["exploitation", d.operations != null],
  ];
  return all.filter(([, shown]) => shown).map(([k]) => k);
}
</script>

<template>
  <p class="back">
    <a href="#/briques">{{ t.back }}</a>
  </p>
  <h2 class="pixel name">
    {{ detail.brick.title }}
  </h2>
  <p
    class="meta"
    lang="en"
  >
    {{ t.kind(detail.brick.sync ?? messages.bricks.unknown, detail.brick.health ?? messages.bricks.unknown) }}
  </p>
  <dl class="facts">
    <div>
      <dt>{{ t.owner }}</dt>
      <dd>{{ detail.global ? t.global(detail.brick.owner) : detail.brick.owner }}</dd>
    </div>
  </dl>
  <nav
    class="tabs"
    :aria-label="t.tabsLabel"
  >
    <a
      v-for="k in tabsOf(detail)"
      :key="k"
      class="tab"
      :class="{ current: tab === k }"
      :href="brickHref(detail.namespace, detail.brick.name, k)"
      :aria-current="tab === k ? 'page' : undefined"
    >{{ messages.tabs[k] }}<template v-if="k !== 'deploiement'"><DotIcon name="lock" /><span class="visually-hidden"> ({{ messages.tabs.restricted }})</span></template></a>
  </nav>
  <BuildTab
    v-if="tab === 'build' && detail.build"
    :build="detail.build"
  />
  <OperationsTab
    v-else-if="tab === 'exploitation' && detail.operations"
    :operations="detail.operations"
    :name="detail.brick.title"
  />
  <p
    v-else-if="tab === 'build' || tab === 'exploitation'"
    class="refused"
  >
    {{ messages.notFound.body }}
  </p>
  <template v-else>
    <p>
      <a
        v-if="safeHref(detail.brick.link)"
        :href="safeHref(detail.brick.link)"
        target="_blank"
        rel="noopener noreferrer"
        :aria-label="messages.bricks.linkLabel(detail.brick.title)"
      >{{ t.link }}<DotIcon name="out" /></a>
    </p>
  </template>
  <section
    v-if="detail.warnings.length > 0"
    aria-labelledby="brick-warnings-title"
  >
    <h3 id="brick-warnings-title">
      {{ t.warnings }}
    </h3>
    <ul>
      <li
        v-for="w in detail.warnings"
        :key="w"
        class="refused"
        lang="en"
      >
        {{ w }}
      </li>
    </ul>
  </section>
</template>

<style scoped>
.back { margin: 0 0 var(--s4); }
.name { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); overflow-wrap: anywhere; }
h3 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: var(--s5) 0 var(--s2);
}
.facts { display: flex; flex-wrap: wrap; gap: var(--s5); margin: var(--s3) 0 var(--s5); }
.facts dt {
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.facts dd { margin: 0; overflow-wrap: anywhere; }
.tabs { display: flex; flex-wrap: wrap; border: 1px solid var(--rule-strong); width: fit-content; margin: 0 0 var(--s4); }
.tab {
  padding: var(--s2) var(--s3);
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-decoration: none;
}
.tab.current { background: var(--ink); color: var(--ground); font-weight: 700; }
.refused { color: var(--copper); overflow-wrap: anywhere; }
ul { margin: 0; padding-left: var(--s5); }
</style>
