<script setup lang="ts">
// « Mon périmètre » (RFC 0013 phase 2, maquette 0013-accueil): what is
// mine, in one read. A line of what it covers, the verdict in a sentence,
// then my projects, what blocks, my workspaces and the platform's bricks;
// every list in full, the objects before the queue of problems. A list
// that could not be read says so in its section; the page still stands.
import { computed } from "vue";
import type { Brick, Meme, ProjectSummary, WorkspaceList } from "../client";
import { needsAttention } from "../bricks";
import { isMine, needsAction } from "../catalogue";
import { formatDate, messages } from "../messages";
import { countLevels, type QueueRow } from "../queue";
import { blockingHref } from "../route";
import BricksTable from "./BricksTable.vue";
import HomeQueue from "./HomeQueue.vue";
import MemeWidget from "./MemeWidget.vue";
import ProjectsTable from "./ProjectsTable.vue";
import WorkspacesTable from "./WorkspacesTable.vue";

const props = defineProps<{
  workspaces: WorkspaceList;
  rows: readonly QueueRow[];
  blocksTruncated: boolean;
  /** `undefined`: not readable. */
  projects: readonly ProjectSummary[] | undefined;
  bricks: readonly Brick[] | undefined;
  /** RFC 0019: the platform's alerts, for « plateforme » only (never the verdict). */
  platformRows?: readonly QueueRow[] | undefined;
  updatedAt: string | undefined;
  memes: Meme[];
}>();
const h = messages.home;

const mine = computed(() => props.projects?.filter(isMine));
const teams = computed(() => [...new Set((mine.value ?? []).map((p) => p.team))].sort());
const counts = computed(() => countLevels(props.rows));
const mineAction = computed(() => mine.value?.filter(needsAction).length ?? 0);
const running = computed(() => props.workspaces.items.filter((w) => w.state === "running").length);
const bricksAttention = computed(() => props.bricks?.filter(needsAttention).length ?? 0);

/** The first row, in words: what the verdict calls the most urgent. */
const urgent = computed(() => {
  const r = props.rows[0];
  if (r === undefined) {
    return undefined;
  }
  switch (r.kind) {
    case "workspace":
      return h.urgentWorkspace(r.w.name, r.headline);
    case "ci":
      return h.urgentCi(r.f.status, r.f.name);
    case "check":
      return h.urgentCheck(r.title);
    // Never in the default rows (RFC 0018 decision 7); typed for completeness.
    case "brick":
      return h.urgentBrick(r.b.title);
    case "alert":
      return h.urgentAlert(r.a.alert.name, r.a.name);
    case "source":
      return h.urgentSource(r.id);
  }
});

/** Already at `/ce-qui-bloque`: the focus moves here. */
function again(): void {
  if (window.location.pathname === blockingHref()) {
    document.getElementById("bloque")?.focus();
  }
}

const summary = computed(() =>
  h.summary({
    teams: teams.value,
    projects: mine.value?.length,
    workspaces: props.workspaces.items.length,
    bricks: props.bricks?.length,
    at: props.updatedAt === undefined ? undefined : formatDate(props.updatedAt),
  }),
);
</script>

<template>
  <div class="home">
    <p class="meta lead">
      {{ summary }}
    </p>
    <div
      class="verdict"
      :class="{ calm: rows.length === 0 }"
    >
      <p v-if="rows.length === 0">
        {{ h.clear }}
      </p>
      <p v-else>
        <strong>{{ h.verdict(counts.todo, counts.watch) }}</strong>
        {{ urgent }}
      </p>
      <a
        v-if="rows.length > 0"
        class="ctl"
        :href="blockingHref()"
        @click="again"
      >{{ h.seeQueue }}</a>
    </div>

    <section aria-labelledby="projets">
      <h2
        id="projets"
        class="sec"
      >
        <span class="pixel">{{ h.projects }}</span><span class="count"><span class="visually-hidden">, </span><template v-if="mine === undefined"><span aria-hidden="true">{{ h.unknown }}</span><span class="visually-hidden">{{ messages.bay.unknownSpoken }}</span></template><template v-else>{{ h.projectsCount(mine.length, mineAction) }}</template></span>
      </h2>
      <p
        v-if="mine === undefined"
        class="none"
      >
        {{ h.projectsUnreadable }}
      </p>
      <p
        v-else-if="mine.length === 0"
        class="none"
      >
        {{ h.projectsNone }}
      </p>
      <ProjectsTable
        v-else
        :projects="mine"
        bare
      />
    </section>

    <HomeQueue
      :rows="rows"
      :truncated="blocksTruncated"
      :bricks="bricks"
      :platform="platformRows"
    />

    <section aria-labelledby="workspaces">
      <h2
        id="workspaces"
        class="sec"
      >
        <span class="pixel">{{ h.workspaces }}</span><span class="count"><span class="visually-hidden">, </span>{{ h.workspacesCount(workspaces.items.length, running) }}</span>
      </h2>
      <WorkspacesTable
        :list="workspaces"
        bare
      />
    </section>

    <section aria-labelledby="briques">
      <h2
        id="briques"
        class="sec"
      >
        <span class="pixel">{{ h.bricks }}</span><span class="count"><span class="visually-hidden">, </span><template v-if="bricks === undefined"><span aria-hidden="true">{{ h.unknown }}</span><span class="visually-hidden">{{ messages.bay.unknownSpoken }}</span></template><template v-else>{{ h.bricksCount(bricks.length, bricksAttention) }}</template></span>
      </h2>
      <p
        v-if="bricks === undefined"
        class="none"
      >
        {{ h.bricksUnreadable }}
      </p>
      <p
        v-else-if="bricks.length === 0"
        class="none"
      >
        {{ messages.bricks.empty }}
      </p>
      <BricksTable
        v-else
        :bricks="bricks"
        bare
      />
    </section>

    <div
      v-if="memes.length > 0"
      class="meme"
    >
      <MemeWidget :memes="memes" />
    </div>
  </div>
</template>

<style scoped>
.lead { margin: calc(-1 * var(--s3)) 0 var(--s4); }
.verdict {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--s3);
  padding: var(--s3) var(--s4);
  border: 1px solid var(--copper);
  border-left-width: 4px;
}
.verdict.calm { border-color: var(--rule-strong); }
.verdict p { margin: 0; max-width: 80ch; }
.verdict .ctl { text-decoration: none; white-space: nowrap; }
.sec {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: baseline;
  gap: var(--s3);
  margin: var(--s5) 0 var(--s3);
  padding-bottom: var(--s2);
  border-bottom: 1px solid var(--rule-strong);
  font-size: var(--t-px-sm);
  font-weight: 400;
}
.count { font-family: var(--face-text); font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-dim); }
.none { margin: 0; padding: var(--s3) 0; color: var(--ink-dim); }
.meme { max-width: 400px; margin-top: var(--s5); }
</style>
