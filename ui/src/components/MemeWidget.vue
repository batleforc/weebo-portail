<script setup lang="ts">
// « Meme du jour » (surface brief): one image a day from the list the admin
// configured, same origin only (the CSP allows no other), its alternative
// text required by the server. « Suivant » walks the list.
import { computed, ref } from "vue";
import type { Meme } from "../client";
import { messages } from "../messages";
import DotIcon from "./DotIcon.vue";

const props = defineProps<{ memes: Meme[] }>();
const d = messages.daily;

/** Today's: the day of the year picks it, so everyone sees the same one. */
function dayIndex(n: number): number {
  const now = new Date();
  const day = Math.floor((now.getTime() - new Date(now.getFullYear(), 0, 0).getTime()) / 86_400_000);
  return n === 0 ? 0 : day % n;
}

const offset = ref(0);
const meme = computed(() => props.memes[(dayIndex(props.memes.length) + offset.value) % props.memes.length]);
</script>

<template>
  <section
    v-if="meme"
    class="meme"
    aria-labelledby="meme-title"
  >
    <h2
      id="meme-title"
      class="pixel heading"
    >
      {{ d.meme }}
    </h2>
    <figure>
      <img
        :src="meme.src"
        :alt="meme.alt"
        width="400"
        height="240"
        decoding="async"
      >
      <figcaption>
        <span
          class="visually-hidden"
          aria-live="polite"
        >{{ offset > 0 ? meme.alt : "" }}</span>
        <span>{{ meme.by ? d.by(meme.by) : "" }}</span>
        <button
          v-if="memes.length > 1"
          type="button"
          class="ctl"
          :aria-label="d.nextLabel"
          @click="offset += 1"
        >
          {{ d.next }}<DotIcon name="next" />
        </button>
      </figcaption>
    </figure>
  </section>
</template>

<style scoped>
.heading { font-size: var(--t-px-sm); font-weight: 400; margin: 0; padding: var(--s5) 0 var(--s2); border-bottom: 1px solid var(--rule-strong); }
figure { margin: var(--s3) 0 0; border: 1px solid var(--rule-strong); }
img { display: block; width: 100%; height: auto; max-height: 320px; object-fit: contain; background: var(--ground-raised); }
figcaption {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: var(--s3);
  padding: var(--s2) var(--s3);
  border-top: 1px dashed var(--rule-soft);
  font-size: var(--t-meta);
  color: var(--ink-dim);
}
</style>
