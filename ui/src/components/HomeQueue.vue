<script setup lang="ts">
// « Ce qui bloque » (surface brief): the morning answer. Three groups, each
// sorted à faire before à surveiller: my workspaces that need a gesture,
// the failing CI of my projects, the checks on my projects. One row, one
// state in pattern + word + hue, one gesture at the right edge; the first
// failed workspace's start is the view's one filled action.
import { computed } from "vue";
import type { HomeBlocks, ProjectCheck, Workspace } from "../client";
import { safeHref } from "../bricks";
import { BUILD_CHECKS, diagnosticOf, hasPod, phraseOf, sortChecks, volumeWatched } from "../health";
import { messages } from "../messages";
import { shortCommit } from "../projects";
import { projectHref, workspaceHref } from "../route";
import ClonePanel from "./ClonePanel.vue";
import StateMatrix from "./StateMatrix.vue";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ workspaces: Workspace[]; blocks?: HomeBlocks | undefined }>();
const d = messages.dashboard;
const v = messages.checks.value;

type Level = "todo" | "watch";

const rank = (l: Level): number => (l === "todo" ? 0 : 1);

const workspaceRows = computed(() =>
  props.workspaces
    .map((w) => {
      const flagged = sortChecks(w.checks).filter((c) => c.value === "todo" || c.value === "watch");
      if (flagged.length === 0 && w.diagnostics.length === 0 && w.state !== "failed") {
        return undefined;
      }
      const level: Level = w.state === "failed" || flagged.some((c) => c.value === "todo") ? "todo" : "watch";
      const lines = [...w.diagnostics.map((g) => diagnosticOf(g.name).text), ...flagged.map((c) => phraseOf(c).text)];
      return { w, level, headline: lines[0] ?? d.state.failed, rest: lines.slice(1) };
    })
    .filter((r) => r !== undefined)
    .sort((a, b) => rank(a.level) - rank(b.level)),
);

const failing = computed(() => props.blocks?.failing ?? []);

const checkRows = computed(() => {
  const skipBuild = props.blocks?.failing != null;
  const rows: { key: string; namespace: string; name: string; title: string; c: ProjectCheck; level: Level }[] = [];
  for (const p of props.blocks?.todo ?? []) {
    for (const c of p.checks) {
      if ((c.value === "todo" || c.value === "watch") && !(skipBuild && BUILD_CHECKS.includes(c.name))) {
        rows.push({ key: `${p.namespace}/${p.name}/${c.name}`, namespace: p.namespace, name: p.name, title: p.title ?? p.name, c, level: c.value });
      }
    }
  }
  return rows.sort((a, b) => rank(a.level) - rank(b.level));
});

const counts = computed(() => {
  const levels = [...workspaceRows.value.map((r) => r.level), ...failing.value.map((): Level => "todo"), ...checkRows.value.map((r) => r.level)];
  return { todo: levels.filter((l) => l === "todo").length, watch: levels.filter((l) => l === "watch").length };
});

const kind = (l: Level): "attention" | "stale" => (l === "todo" ? "attention" : "stale");
</script>

<template>
  <section
    class="queue"
    aria-labelledby="queue-title"
  >
    <div class="head">
      <h2
        id="queue-title"
        class="pixel title"
      >
        {{ d.queue }}
      </h2>
      <p class="meta">
        {{ counts.todo + counts.watch === 0 ? d.clear : d.summary(counts.todo, counts.watch) }}
      </p>
    </div>

    <section aria-labelledby="q-ws">
      <h3
        id="q-ws"
        class="group"
      >
        <span class="pixel">{{ d.blockedWorkspaces }}</span><span class="count"><span class="visually-hidden">, </span>{{ workspaceRows.length }}</span>
      </h3>
      <p
        v-if="workspaceRows.length === 0"
        class="none"
      >
        {{ d.nothing }}
      </p>
      <ul
        v-else
        class="rows"
      >
        <li
          v-for="r in workspaceRows"
          :key="r.w.name"
        >
          <StateMatrix
            :kind="kind(r.level)"
            :word="v[r.level]"
          />
          <div class="what">
            <a
              class="name"
              :href="workspaceHref(r.w.name)"
            >{{ r.w.name }}</a>
            <span class="text">{{ r.headline }}</span>
            <span
              v-for="t in r.rest"
              :key="t"
              class="detail"
            >{{ t }}</span>
            <div
              v-if="hasPod(r.w)"
              class="clone"
            >
              <ClonePanel
                :name="r.w.name"
                :emphasised="volumeWatched(r.w)"
              />
            </div>
          </div>
          <div class="act">
            <a
              class="ctl"
              :class="{ primary: r === workspaceRows[0] && r.w.state === 'failed' }"
              :href="r.w.open.url"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="d.openLabel[r.w.open.kind](r.w.name)"
            >{{ d.open[r.w.open.kind] }}<DotIcon name="out" /></a>
          </div>
        </li>
      </ul>
    </section>

    <section
      v-if="blocks?.failing"
      aria-labelledby="q-ci"
    >
      <h3
        id="q-ci"
        class="group"
      >
        <span class="pixel">{{ d.failing }}</span><span class="count"><span class="visually-hidden">, </span>{{ failing.length }}</span>
      </h3>
      <p
        v-if="failing.length === 0"
        class="none"
      >
        {{ d.failingEmpty }}
      </p>
      <ul
        v-else
        class="rows"
      >
        <li
          v-for="f in failing"
          :key="`${f.namespace}/${f.name}/${f.status}`"
        >
          <StateMatrix
            kind="attention"
            :word="v.todo"
          />
          <div class="what">
            <a
              class="name"
              :href="projectHref(f.namespace, f.name, 'build')"
            >{{ f.name }}</a>
            <code class="text">{{ f.status }}</code>
            <span
              v-if="f.branch && f.commit"
              class="detail"
            >{{ d.failingAt(f.branch, shortCommit(f.commit) ?? "") }}</span>
          </div>
          <div class="act">
            <a
              v-if="safeHref(f.link)"
              class="ctl"
              :href="safeHref(f.link)"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="d.failingLink(f.status, f.name)"
            >{{ messages.build.linkText }}<DotIcon name="out" /></a>
          </div>
        </li>
      </ul>
    </section>

    <section
      v-if="blocks"
      aria-labelledby="q-checks"
    >
      <h3
        id="q-checks"
        class="group"
      >
        <span class="pixel">{{ d.checks }}</span><span class="count"><span class="visually-hidden">, </span>{{ checkRows.length }}</span>
      </h3>
      <p
        v-if="checkRows.length === 0"
        class="none"
      >
        {{ d.todoEmpty }}
      </p>
      <ul
        v-else
        class="rows"
      >
        <li
          v-for="r in checkRows"
          :key="r.key"
        >
          <StateMatrix
            :kind="kind(r.level)"
            :word="v[r.level]"
          />
          <div class="what">
            <a
              class="name"
              :href="projectHref(r.namespace, r.name, BUILD_CHECKS.includes(r.c.name) ? 'build' : r.c.name === 'argocd' || r.c.name === 'objects' ? 'deploiement' : 'code')"
            >{{ r.title }}</a>
            <span class="text">{{ phraseOf(r.c).text }}</span>
            <span
              v-if="r.c.message"
              class="detail"
              lang="en"
            >{{ r.c.message }}</span>
          </div>
        </li>
      </ul>
    </section>

    <p
      v-if="blocks?.truncated"
      class="meta"
    >
      {{ d.blocksTruncated }}
    </p>
  </section>
</template>

<style scoped>
.head { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: var(--s3); padding: var(--s5) 0 var(--s2); }
.title { font-size: var(--t-px-md); font-weight: 700; margin: 0; }
.head .meta { margin: 0; }
.group {
  display: flex;
  justify-content: space-between;
  align-items: baseline;
  margin: var(--s5) 0 0;
  padding-bottom: var(--s2);
  border-bottom: 1px solid var(--rule-strong);
  font-size: var(--t-px-sm);
  font-weight: 400;
}
.count { font-family: var(--face-text); font-size: var(--t-row); color: var(--ink-dim); }
.none { margin: 0; padding: var(--s3) 0; color: var(--ink-dim); border-bottom: 1px dashed var(--rule-soft); }
.rows { list-style: none; margin: 0; padding: 0; }
.rows li {
  display: grid;
  grid-template-columns: 9.5rem minmax(0, 1fr) auto;
  gap: var(--s4);
  align-items: baseline;
  padding: var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
}
.what { display: flex; flex-wrap: wrap; column-gap: var(--s3); row-gap: var(--s1); align-items: baseline; min-width: 0; }
.name { font-size: var(--t-row); overflow-wrap: anywhere; }
.text { font-size: var(--t-row); overflow-wrap: anywhere; }
.detail { flex-basis: 100%; font-size: var(--t-meta); color: var(--ink-dim); overflow-wrap: anywhere; }
.clone { flex-basis: 100%; margin-top: var(--s1); }
.act { display: flex; flex-wrap: wrap; gap: var(--s2); justify-content: flex-end; align-items: flex-start; }
.act .ctl { text-decoration: none; white-space: nowrap; }
@media (max-width: 720px) {
  .rows li { grid-template-columns: minmax(0, 1fr); gap: var(--s2); }
  .act { justify-content: flex-start; }
}
</style>
