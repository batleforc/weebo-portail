<script setup lang="ts">
// The « à faire » page of a team (RFC 0008 §4.5): the checks to do and to
// watch of its projects, each with the way to its Déploiement tab.
import type { TeamTodo } from "../client";
import { messages } from "../messages";
import { projectHref } from "../route";
import CheckList from "./CheckList.vue";

defineProps<{ todo: TeamTodo }>();
const t = messages.todo;
</script>

<template>
  <h2 class="pixel name">
    {{ t.title(todo.team) }}
  </h2>
  <p
    v-if="todo.items.length === 0"
    class="panel"
  >
    {{ t.empty(todo.team) }}
  </p>
  <template v-else>
    <p class="meta">
      {{ t.caption(todo.items.length) }}
    </p>
    <section
      v-for="p in todo.items"
      :key="`${p.namespace}/${p.name}`"
      class="project"
      :aria-labelledby="`todo-${p.namespace}-${p.name}`"
    >
      <h3 :id="`todo-${p.namespace}-${p.name}`">
        <a :href="projectHref(p.namespace, p.name)">{{ p.title ?? p.name }}</a>
      </h3>
      <CheckList
        :checks="p.checks"
        :link="{ href: projectHref(p.namespace, p.name, 'deploiement'), text: t.open(p.title ?? p.name) }"
      />
    </section>
  </template>
  <p
    v-if="todo.truncated"
    class="meta"
  >
    {{ t.truncated }}
  </p>
</template>

<style scoped>
.name { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); overflow-wrap: anywhere; }
.project { margin: var(--s5) 0 0; }
h3 { font-size: var(--t-row); font-weight: 700; margin: 0 0 var(--s2); overflow-wrap: anywhere; }
</style>
