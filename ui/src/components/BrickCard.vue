<script setup lang="ts">
// The card of a brick (RFC 0008 §4.5, correction V7; RFC 0013 phase 3):
// the same card as a project, reduced to the dimensions it has. A
// breadcrumb with its state, a band of three cells, the sections one
// below the other. Build and Exploitation are read only when the
// apiserver let the viewer read them (its owner, decision R5): otherwise
// they say « Réservé ».
import { computed, nextTick } from "vue";
import type { Brick, BrickDetail, ProjectSummary, WorkspaceList } from "../client";
import { needsAttention, safeHref } from "../bricks";
import { markOf } from "../catalogue";
import { formatDate, messages } from "../messages";
import { brickDeployState, deployedBy } from "../projects";
import { brickHref, egoHref, projectHref, type BrickTab } from "../route";
import BuildTab from "./BuildTab.vue";
import DotIcon from "./DotIcon.vue";
import OperationsTab from "./OperationsTab.vue";
import RelatedUses from "./RelatedUses.vue";
import StateMatrix from "./StateMatrix.vue";

// RFC 0016: the lists the session already read, to resolve relations against.
const props = defineProps<{ detail: BrickDetail; projects?: readonly ProjectSummary[] | undefined; bricks?: readonly Brick[] | undefined; workspaces?: WorkspaceList | undefined }>();

/** The bricks to resolve against, this one as its card read it (with its relations). */
const known = computed((): Brick[] => [
  props.detail.brick,
  ...(props.bricks ?? []).filter((b) => b.namespace !== props.detail.brick.namespace || b.name !== props.detail.brick.name),
]);
const t = messages.brick;
const p = messages.project;

type Cell = { tab: BrickTab; restricted: boolean; kind?: "ok" | "stale" | "attention"; word: string; detail?: string };

/** A band cell already at its address: the focus moves to its section. */
function again(tab: string): void {
  void nextTick(() => document.getElementById(`sec-${tab}`)?.focus());
}

const attention = computed(() => needsAttention(props.detail.brick));
/** RFC 0017: the listed project whose repository deploys it; absent for whoever does not list it. */
const deployer = computed(() => deployedBy(props.detail.brick, props.projects ?? []));

const band = computed((): Cell[] => {
  const d = props.detail;
  const build = d.build ? markOf(d.build.checks) : undefined;
  return [
    { tab: "deploiement", restricted: false, kind: attention.value ? "attention" : "ok", word: attention.value ? messages.bricks.attention : messages.bricks.ok },
    build === undefined
      ? { tab: "build", restricted: true, word: p.reservedWord, detail: p.reservedDetail }
      : build === "none"
        ? { tab: "build", restricted: true, word: p.notJudged }
        : { tab: "build", restricted: true, kind: build === "todo" ? "attention" : build === "watch" ? "stale" : "ok", word: messages.projects.marks[build] },
    d.operations
      ? { tab: "exploitation", restricted: true, word: d.operations.links.length > 0 ? p.supervised : p.notJudged }
      : { tab: "exploitation", restricted: true, word: p.reservedWord, detail: p.reservedDetail },
  ];
});
</script>

<template>
  <nav
    class="crumbs"
    :aria-label="p.crumbs"
  >
    <ol>
      <li><a href="/briques">{{ messages.bricks.title }}</a></li>
      <li>
        <a
          :href="brickHref(detail.namespace, detail.brick.name)"
          aria-current="page"
        >{{ detail.brick.name }}</a>
      </li>
    </ol>
    <StateMatrix
      :kind="attention ? 'attention' : 'ok'"
      :word="attention ? messages.bricks.attention : messages.bricks.ok"
    />
  </nav>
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

  <ol
    class="band"
    :aria-label="p.band"
  >
    <li
      v-for="c in band"
      :key="c.tab"
    >
      <a
        :href="brickHref(detail.namespace, detail.brick.name, c.tab)"
        @click="again(c.tab)"
      >
        <span class="dim">{{ messages.tabs[c.tab] }}<template v-if="c.restricted"><DotIcon name="lock" /><span class="visually-hidden"> ({{ messages.tabs.restricted }})</span></template></span>
        <StateMatrix
          v-if="c.kind"
          :kind="c.kind"
          :word="c.word"
        />
        <span
          v-else
          class="word"
        >{{ c.word }}</span>
        <span
          v-if="c.detail"
          class="detail"
        >{{ c.detail }}</span>
      </a>
    </li>
  </ol>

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

  <!-- RFC 0016: what the brick uses, by its Application's annotation, and who uses it. -->
  <section aria-labelledby="brick-related-title">
    <h3 id="brick-related-title">
      {{ messages.project.related }}
    </h3>
    <p class="see-graph">
      <a :href="egoHref('brick', detail.brick.namespace, detail.brick.name)">{{ messages.graph.seeGraph }}</a>
    </p>
    <RelatedUses
      :self="detail.brick"
      :projects="projects ?? []"
      :bricks="known"
      :workspaces="workspaces"
    />
  </section>

  <section
    id="sec-deploiement"
    tabindex="-1"
    aria-labelledby="brick-deploy-title"
  >
    <h3 id="brick-deploy-title">
      {{ messages.tabs.deploiement }}
    </h3>
    <p
      v-if="detail.brick.revision"
      class="meta"
    >
      <code>{{ t.revision(detail.brick.revision.slice(0, 7), detail.brick.deployedAt ? formatDate(detail.brick.deployedAt) : undefined) }}</code>
    </p>
    <p
      v-if="deployer"
      class="deployed-by"
    >
      {{ t.deployedBy(deployer.title ?? deployer.name) }} : {{ brickDeployState(detail.brick, deployer) }}
      <a :href="projectHref(deployer.namespace, deployer.name, 'deploiement')"><span aria-hidden="true">→ </span>{{ t.projectLabel(deployer.title ?? deployer.name) }}</a>
    </p>
    <p v-if="!safeHref(detail.brick.link)">
      {{ t.noLink }}
    </p>
    <p v-else>
      <a
        :href="safeHref(detail.brick.link)"
        target="_blank"
        rel="noopener noreferrer"
        :aria-label="messages.bricks.linkLabel(detail.brick.title)"
      >{{ t.link }}<DotIcon name="out" /></a>
    </p>
  </section>
  <section
    id="sec-build"
    tabindex="-1"
    aria-labelledby="build-title"
  >
    <BuildTab
      v-if="detail.build"
      :build="detail.build"
    />
    <template v-else>
      <h3 id="build-title">
        {{ messages.tabs.build }}
      </h3>
      <p class="refused">
        {{ p.reserved }}
      </p>
    </template>
  </section>
  <section
    id="sec-exploitation"
    tabindex="-1"
    aria-labelledby="operations-title"
  >
    <OperationsTab
      :operations="detail.operations"
      :name="detail.brick.title"
    />
  </section>
</template>

<style scoped>
.name { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); overflow-wrap: anywhere; }
h3 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: var(--s5) 0 var(--s2);
}
.crumbs {
  position: sticky;
  top: 0;
  z-index: 1;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--s3);
  margin: calc(-1 * var(--s5)) 0 var(--s4);
  padding: var(--s3) 0;
  background: var(--ground);
  border-bottom: 1px dashed var(--rule-soft);
}
.crumbs ol { display: flex; flex-wrap: wrap; gap: var(--s2); list-style: none; margin: 0; padding: 0; font-size: var(--t-meta); }
.crumbs li + li::before { content: "/"; margin-right: var(--s2); color: var(--ink-dim); }
.crumbs a { color: var(--ink-dim); }
.crumbs a[aria-current] { color: var(--ink); text-decoration: none; }
.facts { display: flex; flex-wrap: wrap; gap: var(--s5); margin: var(--s3) 0 var(--s5); }
.facts dt {
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.facts dd { margin: 0; overflow-wrap: anywhere; }
.band {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  list-style: none;
  margin: 0 0 var(--s4);
  padding: 0;
  border: 1px solid var(--rule-strong);
}
.band li { border-right: 1px solid var(--rule-soft); min-width: 0; }
.band li:last-child { border-right: 0; }
.band a { display: flex; flex-direction: column; gap: var(--s2); height: 100%; padding: var(--s3); color: var(--ink); text-decoration: none; }
.band a:hover { background: var(--ground-raised); }
.band .dim { font-size: var(--t-meta); letter-spacing: 0.14em; text-transform: uppercase; color: var(--ink-dim); }
.band .detail { font-size: var(--t-meta); color: var(--ink-dim); }
.band .word { font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-dim); }
section[tabindex]:focus { outline: none; }
section[tabindex]:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.refused { color: var(--copper); overflow-wrap: anywhere; }
ul { margin: 0; padding-left: var(--s5); }
.see-graph { margin: 0 0 var(--s3); font-size: var(--t-meta); }
</style>
