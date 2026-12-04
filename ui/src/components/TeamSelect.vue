<script setup lang="ts">
// RFC 0018 phase 4's Team filter: « toutes », each team of the rows,
// « plateforme » (the bricks). Shared by « Ce qui bloque » and Déploiements.
import { computed } from "vue";
import { messages } from "../messages";
import type { TeamFilter } from "../queue";

defineProps<{ teams: readonly string[] }>();
const filter = defineModel<TeamFilter>({ required: true });
const d = messages.dashboard;

/** `all`, `platform`, or `team:<name>`: a native select's value. */
const choice = computed({
  get: (): string => (filter.value.kind === "team" ? `team:${filter.value.team}` : filter.value.kind),
  set: (v: string) => {
    filter.value = v === "platform" ? { kind: "platform" } : v.startsWith("team:") ? { kind: "team", team: v.slice("team:".length) } : { kind: "all" };
  },
});
</script>

<template>
  <label class="team">
    <span class="meta">{{ d.filterTeam }}</span>
    <select v-model="choice">
      <option value="all">{{ d.filterAll }}</option>
      <option
        v-for="team in teams"
        :key="team"
        :value="`team:${team}`"
      >{{ team }}</option>
      <option value="platform">{{ d.filterPlatform }}</option>
    </select>
  </label>
</template>

<style scoped>
.team { display: flex; align-items: center; gap: var(--s3); margin: 0 0 var(--s3); }
.team select {
  background: var(--ground);
  color: var(--ink);
  font-family: var(--face-text);
  font-size: var(--t-meta);
  letter-spacing: 0.06em;
  padding: var(--s3);
  border: 1px solid var(--rule-strong);
  border-radius: var(--radius);
}
</style>
