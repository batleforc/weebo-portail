<script setup lang="ts">
// A plugin's tab (RFC 0020 §4.2, §6.4): its `CatalogPanel`, read with the
// person's rights, rendered by typed blocks. Text is text (never HTML nor
// Markdown, T4); a link is one only when https. One renderer for every
// plugin: adding one never touches this file.
import { computed, onMounted, ref } from "vue";
import { fetchPanel, type Failure } from "../api";
import type { PanelView, ProjectCheck } from "../client";
import { safeHref } from "../bricks";
import { formatDate, messages } from "../messages";
import CheckList from "./CheckList.vue";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ namespace: string; name: string; tabKey: string; title: string; checks: readonly ProjectCheck[] }>();
const t = messages.panel;
const panel = ref<PanelView>();
const failure = ref<Failure>();
const headId = `panel-${props.tabKey}-title`;

onMounted(async () => {
  const r = await fetchPanel(props.namespace, props.name, props.tabKey);
  if (r.ok) {
    panel.value = r.value;
  } else {
    failure.value = r.failure;
  }
});

/** A `stamp` with no date says nothing: left out. */
const shownBlocks = computed(() => (panel.value?.blocks ?? []).filter((b) => b.type !== "stamp" || panel.value?.observedAt));

/** A `checks` block: the project's checks it names, as the page reads them. */
function named(names: readonly string[]): ProjectCheck[] {
  return props.checks.filter((c) => names.includes(c.name));
}
</script>

<template>
  <div>
    <h3 :id="headId">
      {{ title }}
    </h3>
    <!-- Read after the mount: the outcome is announced (RGAA 7.5). -->
    <p
      role="status"
      :class="failure ? 'refused' : 'meta'"
    >
      <template v-if="failure">
        {{ failure === "notFound" ? t.refused : t.unavailable }}
      </template>
      <template v-else-if="!panel">
        {{ t.loading }}
      </template>
    </p>
    <template v-if="panel">
      <p
        v-if="panel.error"
        class="refused"
      >
        {{ t.error(panel.error) }}
      </p>
      <p v-if="panel.blocks.length === 0">
        {{ t.empty }}
      </p>
      <section
        v-for="(b, i) in shownBlocks"
        :key="i"
        class="block"
        :aria-labelledby="b.title && b.type !== 'table' ? `${headId}-${String(i)}` : undefined"
      >
        <h4
          v-if="b.title && b.type !== 'table'"
          :id="`${headId}-${String(i)}`"
        >
          {{ b.title }}
        </h4>
        <p
          v-if="b.type === 'text'"
          class="text"
        >
          {{ b.body }}
        </p>
        <dl
          v-else-if="b.type === 'facts'"
          class="facts"
        >
          <div
            v-for="(f, j) in b.items"
            :key="j"
          >
            <dt>{{ f.label }}</dt>
            <dd>
              <a
                v-if="safeHref(f.url)"
                :href="safeHref(f.url)"
                target="_blank"
                rel="noopener noreferrer"
              >{{ f.value ?? f.label }}<DotIcon name="out" /><span class="visually-hidden"> {{ t.newTab }}</span></a>
              <template v-else>
                {{ f.value ?? "—" }}
              </template>
              <span
                v-if="f.unit"
                class="unit"
              > {{ f.unit }}</span>
            </dd>
          </div>
        </dl>
        <ul
          v-else-if="b.type === 'links'"
          class="links"
        >
          <li
            v-for="(l, j) in b.items"
            :key="j"
          >
            <a
              v-if="safeHref(l.url)"
              :href="safeHref(l.url)"
              target="_blank"
              rel="noopener noreferrer"
            >{{ l.label }}<DotIcon name="out" /><span class="visually-hidden"> {{ t.newTab }}</span></a>
            <template v-else>
              {{ l.label }}
            </template>
          </li>
        </ul>
        <div
          v-else-if="b.type === 'table'"
          class="table-wrap"
        >
          <table>
            <caption :class="{ 'visually-hidden': !b.title }">
              {{ b.title ?? title }}
            </caption>
            <thead>
              <tr>
                <th
                  v-for="c in b.columns"
                  :key="c"
                  scope="col"
                >
                  {{ c }}
                </th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="(row, j) in b.rows"
                :key="j"
              >
                <td
                  v-for="(cell, k) in row"
                  :key="k"
                >
                  <a
                    v-if="safeHref(cell.url)"
                    :href="safeHref(cell.url)"
                    target="_blank"
                    rel="noopener noreferrer"
                  >{{ cell.text }}<DotIcon name="out" /><span class="visually-hidden"> {{ t.newTab }}</span></a>
                  <template v-else>
                    {{ cell.text }}
                  </template>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <template v-else-if="b.type === 'checks'">
          <CheckList
            v-if="named(b.checks).length > 0"
            :checks="named(b.checks)"
          />
          <p
            v-else
            class="meta"
          >
            {{ t.unknownChecks }}
          </p>
        </template>
        <p
          v-else-if="b.type === 'stamp'"
          class="meta"
        >
          {{ t.stamp(formatDate(panel.observedAt ?? ""), panel.source ?? undefined) }}
        </p>
      </section>
    </template>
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
.meta, .unit { color: var(--ink-dim); }
.text { white-space: pre-line; max-width: 72ch; }
.facts { display: grid; grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr)); gap: var(--s3); margin: 0; }
.facts dt { font-size: var(--t-meta); color: var(--ink-dim); }
.facts dd { margin: 0; overflow-wrap: anywhere; }
.links { margin: 0; padding-left: var(--s4); }
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; border-collapse: collapse; font-size: var(--t-row); }
caption { text-align: left; color: var(--ink-dim); font-size: var(--t-meta); }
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
tbody td {
  text-align: left;
  padding: var(--s3) var(--s3) var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
  vertical-align: baseline;
  overflow-wrap: anywhere;
}
</style>
