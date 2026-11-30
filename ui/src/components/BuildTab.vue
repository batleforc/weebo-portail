<script setup lang="ts">
// The Build tab of a project or a brick (RFC 0008 §4.5): the statuses of
// the head commit of the default branch, each with its link to the run on
// the forge (which applies its own rights), and the `ci` and `lint`
// checks. A refusal of the forge does not look like a project without CI.
import type { ProjectBuild } from "../client";
import { safeHref } from "../bricks";
import { formatDate, messages } from "../messages";
import { shortCommit } from "../projects";
import CheckList from "./CheckList.vue";
import StateMatrix from "./StateMatrix.vue";
import DotIcon from "./DotIcon.vue";

defineProps<{ build: ProjectBuild }>();
const t = messages.build;

function kindOf(state: ProjectBuild["statuses"][number]["state"]): "ok" | "stale" | "attention" | undefined {
  switch (state) {
    case "failure":
      return "attention";
    case "pending":
      return "stale";
    case "success":
      return "ok";
    case "other":
      return undefined;
  }
}
</script>

<template>
  <!-- Its region is the card's section (RFC 0013 phase 3), named by this h3. -->
  <div>
    <h3 id="build-title">
      {{ t.title }}
    </h3>
    <p
      v-if="build.permissionMissing"
      class="refused"
    >
      {{ t.permissionMissing }}
    </p>
    <p v-else-if="build.statuses.length === 0">
      {{ t.none }}
    </p>
    <template v-else>
      <p
        v-if="build.branch && build.commit"
        class="meta"
      >
        {{ t.head(build.branch, shortCommit(build.commit) ?? "") }}
      </p>
      <div class="table-wrap">
        <table>
          <caption class="visually-hidden">
            {{ t.title }}
          </caption>
          <thead>
            <tr>
              <th scope="col">
                {{ t.colName }}
              </th>
              <th scope="col">
                {{ t.colState }}
              </th>
              <th scope="col">
                {{ t.colDate }}
              </th>
              <th scope="col">
                {{ t.colLink }}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="s in build.statuses"
              :key="s.name"
            >
              <th
                scope="row"
                class="slug"
              >
                <code>{{ s.name }}</code>
                <span
                  v-if="s.lint"
                  class="tag"
                > ({{ t.lint }})</span>
              </th>
              <td>
                <StateMatrix
                  v-if="kindOf(s.state)"
                  :kind="kindOf(s.state) ?? 'ok'"
                  :word="t.state[s.state]"
                />
                <template v-else>
                  {{ t.state[s.state] }}
                </template>
              </td>
              <td>{{ s.date ? formatDate(s.date) : "" }}</td>
              <td>
                <a
                  v-if="safeHref(s.link)"
                  :href="safeHref(s.link)"
                  target="_blank"
                  rel="noopener noreferrer"
                  :aria-label="t.linkLabel(s.name)"
                >{{ t.linkText }}<DotIcon name="out" /></a>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p class="meta">
        {{ t.forgeRights }}
      </p>
    </template>
    <section
      v-if="build.checks.length > 0"
      aria-labelledby="build-checks-title"
    >
      <h4 id="build-checks-title">
        {{ t.checks }}
      </h4>
      <CheckList :checks="build.checks" />
    </section>
  </div>
</template>

<style scoped>
h3, h4 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: var(--s5) 0 var(--s2);
}
.refused { color: var(--copper); max-width: 72ch; }
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; border-collapse: collapse; font-size: var(--t-row); }
thead th {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-align: left;
  padding: 0 var(--s3) var(--s2) 0;
  border-bottom: 1px solid var(--rule-strong);
}
tbody th, tbody td {
  text-align: left;
  font-weight: 400;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  vertical-align: baseline;
}
.slug { overflow-wrap: anywhere; }
.tag { color: var(--ink-dim); font-size: var(--t-meta); }
</style>
