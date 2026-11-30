<script setup lang="ts">
// « Ce qui bloque » (RFC 0013 phase 2, maquette 0013-accueil): one table of
// what asks for a gesture, à faire before à surveiller; my workspaces, the
// failing CI of my projects, the checks on my projects. One row, one state
// in pattern + word + hue, one gesture at the right edge; the first failed
// workspace's start is the view's one filled action.
import { computed } from "vue";
import { safeHref } from "../bricks";
import { hasPod, phraseOf, volumeWatched } from "../health";
import { messages } from "../messages";
import { shortCommit } from "../projects";
import { countLevels, type QueueRow } from "../queue";
import { projectHref, workspaceHref } from "../route";
import ClonePanel from "./ClonePanel.vue";
import DotIcon from "./DotIcon.vue";
import StateMatrix from "./StateMatrix.vue";

const props = defineProps<{ rows: readonly QueueRow[]; truncated: boolean }>();
const d = messages.dashboard;
const v = messages.checks.value;

const counts = computed(() => countLevels(props.rows));
</script>

<template>
  <section
    class="queue"
    aria-labelledby="bloque"
  >
    <h2
      id="bloque"
      class="sec"
      tabindex="-1"
    >
      <span class="pixel">{{ d.queue }}</span><span class="count"><span class="visually-hidden">, </span>{{ rows.length === 0 ? d.clear : d.summary(counts.todo, counts.watch) }}</span>
    </h2>
    <div
      v-if="rows.length > 0"
      class="table-wrap"
    >
      <table aria-labelledby="bloque">
        <thead>
          <tr>
            <th
              scope="col"
              class="c-state"
            >
              {{ d.colState }}
            </th>
            <th scope="col">
              {{ d.colObject }}
            </th>
            <th scope="col">
              {{ d.colWhat }}
            </th>
            <th
              scope="col"
              class="c-act"
            >
              {{ d.colGesture }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="r in rows"
            :key="r.key"
          >
            <td class="c-state">
              <StateMatrix
                :kind="r.level === 'todo' ? 'attention' : 'stale'"
                :word="v[r.level]"
              />
            </td>
            <template v-if="r.kind === 'workspace'">
              <th
                scope="row"
                class="name"
              >
                <a :href="workspaceHref(r.w.name)">{{ r.w.name }}</a>
                <span class="sub">{{ d.kind.workspace }}</span>
              </th>
              <td class="what">
                <span class="text">{{ r.headline }}</span>
                <span
                  v-for="t in r.rest"
                  :key="t"
                  class="sub"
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
              </td>
              <td class="c-act">
                <a
                  class="ctl"
                  :class="{ primary: r === rows[0] && r.w.state === 'failed' }"
                  :href="r.w.open.url"
                  target="_blank"
                  rel="noopener noreferrer"
                  :aria-label="d.openLabel[r.w.open.kind](r.w.name)"
                >{{ d.open[r.w.open.kind] }}<DotIcon name="out" /></a>
              </td>
            </template>
            <template v-else-if="r.kind === 'ci'">
              <th
                scope="row"
                class="name"
              >
                <a :href="projectHref(r.f.namespace, r.f.name, 'build')">{{ r.f.name }}</a>
                <span class="sub">{{ d.kind.build }}</span>
              </th>
              <td class="what">
                <span class="text">{{ d.ciFailing }} <code>{{ r.f.status }}</code></span>
                <span
                  v-if="r.f.branch && r.f.commit"
                  class="sub"
                >{{ d.failingAt(r.f.branch, shortCommit(r.f.commit) ?? "") }}</span>
              </td>
              <td class="c-act">
                <a
                  v-if="safeHref(r.f.link)"
                  class="ctl"
                  :href="safeHref(r.f.link)"
                  target="_blank"
                  rel="noopener noreferrer"
                  :aria-label="d.failingLink(r.f.status, r.f.name)"
                >{{ messages.build.linkText }}<DotIcon name="out" /></a>
              </td>
            </template>
            <template v-else>
              <th
                scope="row"
                class="name"
              >
                <a :href="projectHref(r.namespace, r.name, r.tab)">{{ r.title }}</a>
                <span class="sub">{{ d.kind[r.tab] }}</span>
              </th>
              <td class="what">
                <span class="text">{{ phraseOf(r.c).text }}</span>
                <span
                  v-if="r.c.message"
                  class="sub"
                  lang="en"
                >{{ r.c.message }}</span>
              </td>
              <td class="c-act">
                <a
                  class="ctl"
                  :href="projectHref(r.namespace, r.name, r.tab)"
                  :aria-label="d.seeCheckLabel(r.title, d.kind[r.tab])"
                >{{ d.seeCheck }}</a>
              </td>
            </template>
          </tr>
        </tbody>
      </table>
    </div>
    <p
      v-if="truncated"
      class="meta"
    >
      {{ d.blocksTruncated }}
    </p>
  </section>
</template>

<style scoped>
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
.sec:focus { outline: none; }
.sec:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.count { font-family: var(--face-text); font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-dim); }
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; min-width: 640px; border-collapse: collapse; font-size: var(--t-row); }
thead th {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-align: left;
  padding: 0 var(--s3) var(--s2) 0;
  border-bottom: 1px solid var(--rule-strong);
  white-space: nowrap;
}
tbody th, tbody td {
  text-align: left;
  font-weight: 400;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  vertical-align: baseline;
}
tbody tr:hover { background: var(--ground-raised); }
.name { overflow-wrap: anywhere; }
.name a { color: var(--ink); }
.sub { display: block; font-size: var(--t-meta); color: var(--ink-dim); overflow-wrap: anywhere; }
.what { overflow-wrap: anywhere; }
.clone { margin-top: var(--s2); }
.c-state { width: 136px; white-space: nowrap; }
.c-act { text-align: right; white-space: nowrap; }
tbody .c-act { text-align: right; }
.c-act .ctl { text-decoration: none; }
@media (max-width: 900px) {
  .c-state { width: auto; }
}
</style>
