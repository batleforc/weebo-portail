<script setup lang="ts">
// « Vérifier le clone » (RFC 0009 §4.2, §4.5): the end of the clone log is
// read on this click only, with the viewer's account, and forgotten. The
// diagnostic's sentence comes first, then the log, masked by the server
// and shown as text (Vue escapes it, threat T6). The result lands in a
// polite live region (RFC 0009 §11).
import { computed, ref } from "vue";
import { fetchCloneCheck, type CloneResult } from "../api";
import { diagnosticOf } from "../health";
import { messages } from "../messages";

const props = defineProps<{ name: string; emphasised: boolean }>();
const c = messages.clone;
const loading = ref(false);
const result = ref<CloneResult | null>(null);

async function check(): Promise<void> {
  if (loading.value) {
    return;
  }
  loading.value = true;
  try {
    result.value = await fetchCloneCheck(props.name);
  } finally {
    loading.value = false;
  }
}

const read = computed(() => (result.value?.ok === true && result.value.value.outcome === "read" ? result.value.value : null));
const diagnostic = computed(() => (read.value?.diagnostic ? diagnosticOf(read.value.diagnostic) : null));
const log = computed(() => (read.value?.log ? { container: read.value.container, text: read.value.log } : null));

/** The short result, announced: a log read without diagnostic, or why there is none. */
function statusText(r: CloneResult): string {
  if (r.ok) {
    if (r.value.outcome === "read") {
      return r.value.log ? c.nothingKnown : c.empty;
    }
    return c[r.value.outcome];
  }
  if (r.failure === "tooMany") {
    return c.tooMany;
  }
  return r.failure === "unavailable" ? c.unavailable : c.failed;
}
</script>

<template>
  <div class="clone">
    <button
      type="button"
      :class="['ctl', { emphasised }]"
      :aria-disabled="loading"
      :aria-label="c.checkLabel(name)"
      @click="check"
    >
      {{ c.check }}
    </button>
    <!-- Only the short result is announced; the log is read on demand. -->
    <div
      aria-live="polite"
      :aria-busy="loading"
    >
      <p
        v-if="loading"
        class="meta"
      >
        {{ c.reading }}
      </p>
      <p
        v-else-if="diagnostic"
        class="sentence"
      >
        <span aria-hidden="true">⚠ </span><span class="visually-hidden">{{ messages.workspace.problem }} </span><span :lang="diagnostic.known ? undefined : 'en'">{{ diagnostic.text }}</span>
        <span
          v-if="diagnostic.gesture"
          class="gesture"
        >{{ diagnostic.gesture }}</span>
      </p>
      <p v-else-if="result">
        {{ statusText(result) }}
      </p>
    </div>
    <template v-if="!loading && log">
      <p
        :id="`clone-log-${name}`"
        class="meta"
      >
        {{ c.logOf(log.container, name) }}
      </p>
      <pre
        tabindex="0"
        lang="en"
        role="region"
        :aria-labelledby="`clone-log-${name}`"
      >{{ log.text }}</pre>
    </template>
  </div>
</template>

<style scoped>
.clone { margin: var(--s2) 0 0; }
.emphasised { color: var(--copper); border-color: var(--copper); }
.sentence { margin: var(--s2) 0; color: var(--copper); }
.gesture { display: block; color: var(--ink); }
pre {
  margin: 0 0 var(--s3);
  padding: var(--s3);
  border: 1px solid var(--rule-strong);
  max-height: 24rem;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-size: var(--t-meta);
}
</style>
