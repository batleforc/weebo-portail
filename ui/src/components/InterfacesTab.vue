<script setup lang="ts">
// The Interfaces tab of a project (RFC 0008 §4.5): each `kind: API` of its
// descriptor, whether its definition is readable (never its content), a
// definition given as a URL as a link that the operator never downloaded,
// the hosts its IngressRoutes expose, and `api-spec` / `api-exposure`.
import type { Project } from "../client";
import { safeHref } from "../bricks";
import { messages } from "../messages";
import CheckList from "./CheckList.vue";
import StateMatrix from "./StateMatrix.vue";
import DotIcon from "./DotIcon.vue";

defineProps<{ project: Project; checks: Project["checks"] }>();
const t = messages.interfaces;
</script>

<template>
  <!-- Its region is the card's section (RFC 0013 phase 3), named by this h3. -->
  <div>
    <h3 id="interfaces-title">
      {{ t.title }}
    </h3>
    <p v-if="project.interfaces.length === 0">
      {{ t.none }}
    </p>
    <div
      v-else
      class="table-wrap"
    >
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
              {{ t.colKind }}
            </th>
            <th scope="col">
              {{ t.colSpec }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="i in project.interfaces"
            :key="i.name"
          >
            <th
              scope="row"
              class="slug"
            >
              <code>{{ i.name }}</code>
            </th>
            <td>
              {{ i.type }} · {{ i.lifecycle }}
            </td>
            <td>
              <!-- Three Channel: pattern, word and hue for an unreadable one. -->
              <StateMatrix
                v-if="i.spec === 'unreadable'"
                kind="attention"
                :word="t.spec.unreadable"
              />
              <template v-else>
                {{ t.spec[i.spec] }}
              </template>
              <span
                v-if="i.path"
                class="note"
              >{{ t.at(i.path) }}</span>
              <a
                v-if="safeHref(i.link)"
                class="note"
                :href="safeHref(i.link)"
                target="_blank"
                rel="noopener noreferrer"
                :aria-label="t.linkLabel(i.name)"
              >{{ t.linkText }}<DotIcon name="out" /></a>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <p>
      <span class="label">{{ t.exposed }} :</span>
      {{ project.exposedHosts.length > 0 ? project.exposedHosts.join(", ") : t.exposedNone }}
    </p>
    <section
      v-if="checks.length > 0"
      aria-labelledby="interfaces-checks-title"
    >
      <h4 id="interfaces-checks-title">
        {{ t.checks }}
      </h4>
      <CheckList :checks="checks" />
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
.note { display: block; font-size: var(--t-meta); color: var(--ink-dim); overflow-wrap: anywhere; }
a.note { color: inherit; }
.label { color: var(--ink-dim); }
p { overflow-wrap: anywhere; }
</style>
