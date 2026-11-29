<script setup lang="ts">
// Checks as the page says them (RFC 0008 §4.5): the value in pattern,
// word and hue; the check's name; the sentence and its gesture. « Inconnu »
// is written in words only, apart from the three health values.
import { computed } from "vue";
import type { ProjectCheck } from "../client";
import { phraseOf, sortChecks } from "../health";
import { messages } from "../messages";
import StateMatrix from "./StateMatrix.vue";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ checks: readonly ProjectCheck[]; link?: { href: string; text: string } }>();
const v = messages.checks.value;
const rows = computed(() => sortChecks(props.checks).map((c) => ({ c, phrase: phraseOf(c) })));

function kindOf(c: ProjectCheck): "ok" | "stale" | "attention" | undefined {
  switch (c.value) {
    case "todo":
      return "attention";
    case "watch":
      return "stale";
    case "ok":
      return "ok";
    case "unknown":
      return undefined;
  }
}
</script>

<template>
  <ul class="checks">
    <li
      v-for="{ c, phrase } in rows"
      :key="c.name"
    >
      <StateMatrix
        v-if="kindOf(c)"
        :kind="kindOf(c) ?? 'ok'"
        :word="v[c.value]"
      />
      <span
        v-else
        class="unknown"
      >{{ v.unknown }}</span>
      <code class="name">{{ c.name }}</code>
      <span class="phrase">
        {{ phrase.text }}<template v-if="phrase.gesture">
          <DotIcon name="next" /> <span class="visually-hidden"> : </span>{{ phrase.gesture }}
        </template>
        <span
          v-if="c.message"
          class="message"
          lang="en"
        >{{ c.message }}</span>
        <a
          v-if="link"
          class="message"
          :href="link.href"
        >{{ link.text }}</a>
      </span>
    </li>
  </ul>
</template>

<style scoped>
.checks { list-style: none; margin: 0; padding: 0; }
.checks li {
  display: grid;
  grid-template-columns: 11rem 6rem minmax(0, 1fr);
  gap: var(--s3);
  align-items: baseline;
  padding: var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
}
.unknown {
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.phrase { overflow-wrap: anywhere; }
.message { display: block; color: var(--ink-dim); font-size: var(--t-meta); }
@media (max-width: 600px) {
  .checks li { grid-template-columns: minmax(0, 1fr); gap: var(--s1); }
}
</style>
