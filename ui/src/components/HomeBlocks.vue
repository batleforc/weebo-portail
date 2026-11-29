<script setup lang="ts">
// Blocks 2 and 3 of the home page (RFC 0009 §4.5): what there is to do on
// my projects, then the failing CI of my team's projects, one line each.
// Block 3 exists only when a Build tab could be read (RFC 0008 sources on).
import type { HomeBlocks } from "../client";
import { safeHref } from "../bricks";
import { phraseOf } from "../health";
import { messages } from "../messages";
import { shortCommit } from "../projects";
import { projectHref } from "../route";

defineProps<{ blocks: HomeBlocks }>();
const d = messages.dashboard;
const v = messages.checks.value;
</script>

<template>
  <section
    class="block"
    aria-labelledby="home-todo-title"
  >
    <h2
      id="home-todo-title"
      class="pixel heading"
    >
      {{ d.todo }}
    </h2>
    <p v-if="blocks.todo.length === 0">
      {{ d.todoEmpty }}
    </p>
    <ul
      v-else
      class="rows"
    >
      <template
        v-for="p in blocks.todo"
        :key="`${p.namespace}/${p.name}`"
      >
        <li
          v-for="c in p.checks"
          :key="`${p.namespace}/${p.name}/${c.name}`"
        >
          <a
            class="name"
            :href="projectHref(p.namespace, p.name, c.name === 'ci' || c.name === 'lint' ? 'build' : 'code')"
          >{{ p.title ?? p.name }}</a>
          <span :class="c.value">{{ v[c.value] }}</span>
          <span class="phrase">{{ phraseOf(c).text }}</span>
        </li>
      </template>
    </ul>
  </section>
  <section
    v-if="blocks.failing"
    class="block"
    aria-labelledby="home-failing-title"
  >
    <h2
      id="home-failing-title"
      class="pixel heading"
    >
      {{ d.failing }}
    </h2>
    <p v-if="blocks.failing.length === 0">
      {{ d.failingEmpty }}
    </p>
    <ul
      v-else
      class="rows"
    >
      <li
        v-for="f in blocks.failing"
        :key="`${f.namespace}/${f.name}/${f.status}`"
      >
        <a
          class="name"
          :href="projectHref(f.namespace, f.name, 'build')"
        >{{ f.name }}</a>
        <code>{{ f.status }}</code>
        <span
          v-if="f.branch && f.commit"
          class="meta"
        >{{ d.failingAt(f.branch, shortCommit(f.commit) ?? "") }}</span>
        <a
          v-if="safeHref(f.link)"
          :href="safeHref(f.link)"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="d.failingLink(f.status, f.name)"
        >{{ messages.build.linkText }}<span aria-hidden="true"> ↗</span></a>
      </li>
    </ul>
  </section>
  <p
    v-if="blocks.truncated"
    class="meta"
  >
    {{ d.blocksTruncated }}
  </p>
</template>

<style scoped>
.block { margin: var(--s6) 0 0; }
.heading { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); }
.rows { list-style: none; margin: 0; padding: 0; }
.rows li {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--s3);
  padding: var(--s3) 0;
  border-bottom: 1px dashed var(--rule-soft);
}
.name { font-weight: 700; overflow-wrap: anywhere; }
.todo { color: var(--copper); }
.phrase { overflow-wrap: anywhere; }
</style>
