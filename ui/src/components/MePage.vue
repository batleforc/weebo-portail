<script setup lang="ts">
// « Mon compte »: what the token says, next to who the apiserver makes of
// it. Every right in the cluster is bound to the second, which is what to
// look at when a read is refused.
import type { Identity } from "../client";
import { messages } from "../messages";

defineProps<{ identity: Identity }>();
const t = messages.account;
</script>

<template>
  <section aria-labelledby="account-token">
    <h3 id="account-token">
      {{ t.token }}
    </h3>
    <dl class="facts">
      <div>
        <dt>{{ t.email }}</dt>
        <dd>{{ identity.email }}</dd>
      </div>
      <div>
        <dt>{{ t.username }}</dt>
        <dd>{{ identity.username ?? t.none }}</dd>
      </div>
      <div>
        <dt><span lang="en">sub</span></dt>
        <dd>{{ identity.sub ?? t.none }}</dd>
      </div>
      <div>
        <dt>{{ t.groups }}</dt>
        <dd v-if="identity.groups.length === 0">
          {{ t.noGroup }}
        </dd>
        <dd v-else>
          <ul>
            <li
              v-for="g in identity.groups"
              :key="g"
            >
              {{ g }}
            </li>
          </ul>
        </dd>
      </div>
      <div>
        <dt>{{ t.expires }}</dt>
        <dd>
          <time :datetime="identity.expiresAt">{{ new Date(identity.expiresAt).toLocaleString("fr-FR") }}</time>
        </dd>
      </div>
    </dl>
  </section>
  <section aria-labelledby="account-cluster">
    <h3 id="account-cluster">
      {{ t.cluster }}
    </h3>
    <p class="meta">
      {{ t.clusterNote }}
    </p>
    <p
      v-if="!identity.cluster"
      class="panel"
    >
      {{ t.clusterUnknown }}
    </p>
    <dl
      v-else
      class="facts"
    >
      <div>
        <dt>{{ t.clusterUser }}</dt>
        <dd>{{ identity.cluster.username }}</dd>
      </div>
      <div>
        <dt>{{ t.groups }}</dt>
        <dd v-if="identity.cluster.groups.length === 0">
          {{ t.noGroup }}
        </dd>
        <dd v-else>
          <ul>
            <li
              v-for="g in identity.cluster.groups"
              :key="g"
            >
              {{ g }}
            </li>
          </ul>
        </dd>
      </div>
    </dl>
  </section>
</template>

<style scoped>
section { margin: 0 0 var(--s5); }
h3 { font-size: var(--t-row); font-weight: 700; margin: 0 0 var(--s2); }
.facts { margin: 0; }
.facts div {
  display: grid;
  grid-template-columns: minmax(0, 14rem) minmax(0, 1fr);
  gap: var(--s3);
  padding: var(--s2) 0;
  border-bottom: 1px dotted var(--rule);
}
.facts dt { color: var(--ink-dim); }
.facts dd { margin: 0; overflow-wrap: anywhere; }
ul { margin: 0; padding: 0; list-style: none; }
@media (max-width: 40rem) {
  .facts div { grid-template-columns: minmax(0, 1fr); gap: var(--s1); }
}
</style>
