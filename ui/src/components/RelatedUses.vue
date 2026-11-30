<script setup lang="ts">
// « Utilise » and « Utilisé par » of a card's « Objets liés » (RFC 0014
// §4.2, RFC 0016): for a project or a brick, among what the viewer lists,
// resolved without a request. A slot without a line is not shown (RFC 0013
// question 6). A declarer is named `team/name` or by a brick's title, never
// by a project's free title (T2 of RFC 0014); an href only ever comes from a
// listed project or brick.
import { computed } from "vue";
import type { Brick, ProjectSummary } from "../client";
import { messages } from "../messages";
import type { WorkspaceList } from "../client";
import { type Declarer, type Edge, isBrick, isWorkspace, resolve, usedBy, uses } from "../relations";
import { brickHref, projectHref, workspaceHref } from "../route";

const props = defineProps<{
  /** The card's object, as the lists hold it; absent: no slot. */
  self: Declarer | undefined;
  /** The team of the card's project: its own projects go without `team/`. */
  team?: string | null | undefined;
  projects: readonly ProjectSummary[];
  bricks: readonly Brick[];
  /** RFC 0016: the viewer's workspaces, among the users of a brick. */
  workspaces?: WorkspaceList | undefined;
}>();
const t = messages.project;

const related = computed((): { uses: Edge[]; usedBy: Edge[] } => {
  if (props.self === undefined) {
    return { uses: [], usedBy: [] };
  }
  const edges = resolve(props.projects, props.bricks, props.workspaces);
  return { uses: uses(props.self, edges), usedBy: usedBy(props.self, edges) };
});

type Line = { label: string; href?: string; nature?: string; relation: string };

function nameOf(p: ProjectSummary): string {
  return p.team != null && p.team !== props.team ? `${p.team}/${p.name}` : p.name;
}

function relationWord(e: Edge): string {
  return e.type === "consumesApi" && e.api !== undefined ? t.consumesApi(e.api) : messages.graph.relation[e.type];
}

function useLine(e: Edge): Line {
  const relation = relationWord(e);
  switch (e.target.kind) {
    case "project":
      return { label: nameOf(e.target.project), href: projectHref(e.target.project.namespace, e.target.project.name), nature: t.natureProject, relation };
    case "brick":
      return { label: e.target.brick.title, href: brickHref(e.target.brick.namespace, e.target.brick.name), nature: t.natureBrick, relation };
    case "source":
      return { label: e.target.name, nature: t.natureBrick, relation };
    case "unresolved":
      return { label: e.target.written, relation };
  }
}

/** A project always as `team/name`, a brick by its title. */
function usedByLine(e: Edge): Line {
  const d = e.from;
  if (isWorkspace(d)) {
    return { label: d.name, href: workspaceHref(d.name), nature: messages.graph.nature.workspace, relation: relationWord(e) };
  }
  if (isBrick(d)) {
    return { label: d.title, href: brickHref(d.namespace, d.name), nature: t.natureBrick, relation: relationWord(e) };
  }
  return { label: d.team == null ? d.name : `${d.team}/${d.name}`, href: projectHref(d.namespace, d.name), nature: t.natureProject, relation: relationWord(e) };
}

const slots = computed(() =>
  [
    { id: "uses", title: t.uses, lines: related.value.uses.map(useLine) },
    { id: "used-by", title: t.usedBy, lines: related.value.usedBy.map(usedByLine) },
  ].filter((x) => x.lines.length > 0),
);
</script>

<template>
  <div
    v-for="slot in slots"
    :key="slot.id"
    class="slot"
  >
    <h4>
      {{ slot.title }} <span class="count">{{ slot.lines.length }}</span>
    </h4>
    <ul class="uses">
      <li
        v-for="(l, i) in slot.lines"
        :key="i"
      >
        <a
          v-if="l.href"
          :href="l.href"
        >{{ l.label }}</a>
        <span v-else>{{ l.label }}</span>
        <span class="nature">
          <template v-if="l.nature">{{ l.nature }} · </template>{{ l.relation }}<template v-if="!l.nature"> · <strong>{{ t.unresolved }}</strong></template>
        </span>
        <span
          v-if="!l.nature"
          class="help"
        >{{ t.unresolvedHelp }}</span>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.slot { padding: var(--s3) 0; border-bottom: 1px dashed var(--rule-soft); }
h4 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  margin: 0 0 var(--s2);
  color: var(--ink);
}
.count { color: var(--ink-dim); }
.uses { list-style: none; margin: 0; padding: 0; }
.uses li { padding: var(--s1) 0; overflow-wrap: anywhere; }
.uses .nature, .uses .help { display: block; font-size: var(--t-meta); color: var(--ink-dim); }
</style>
