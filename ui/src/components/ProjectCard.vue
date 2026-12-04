<script setup lang="ts">
// The card of a project (RFC 0007 §4.5). A refused project shows its
// reason and its message, nothing else: the denial sits where the project
// would have been (DESIGN.md, « Rule beside its row »). A ready project
// reads in tabs, always in the same order (RFC 0008 §4.5): Code and
// Déploiement in phase 1, both read with the project. Phase 2: the
// technologies of the Code tab; their end of life only when the portal
// shows endoflife.date's data (`eolShown`). Phase 3: the Build tab, only
// when the apiserver let the viewer read it (absent, not greyed), with a
// padlock and its words; its checks count in the health line. Phase 4:
// the Interfaces tab, read with the project. Phase 5: the Exploitation
// tab, like Build only when the apiserver let the viewer read it.
import { computed, nextTick } from "vue";
import type { Brick, PluginView, Project, ProjectCheck, ProjectSummary } from "../client";
import { contactOf, safeHref } from "../bricks";
import { type Mark, markOf } from "../catalogue";
import { CODE_CHECKS, INTERFACE_CHECKS, OPERATIONS_CHECKS, countChecks, phraseOf, sortChecks } from "../health";
import { formatDate, messages } from "../messages";
import { deployState, deployedShown, mirrorNote, shortCommit, supportNote, versionNote } from "../projects";
import { egoHref, isTab, projectHref, projectsHref, todoHref, type CoreTab, type Tab } from "../route";
import BuildTab from "./BuildTab.vue";
import CheckList from "./CheckList.vue";
import InterfacesTab from "./InterfacesTab.vue";
import RelatedUses from "./RelatedUses.vue";
import OperationsTab from "./OperationsTab.vue";
import PanelTab from "./PanelTab.vue";
import StateMatrix from "./StateMatrix.vue";
import DotIcon from "./DotIcon.vue";

// RFC 0014: the lists the session already read, to resolve relations against.
const props = defineProps<{ project: Project; projects?: readonly ProjectSummary[] | undefined; bricks?: readonly Brick[] | undefined; plugins?: readonly PluginView[] | undefined }>();

/** RFC 0020 §6.4: the plugins' tabs the viewer reads, titled by `/me.plugins`. */
const pluginTabs = computed(() =>
  props.project.panels.flatMap((key) => {
    const [id, tab] = key.split(".");
    const p = props.plugins?.find((x) => x.id === id);
    const title = p?.tabs.find((x) => x.id === tab)?.title;
    return p === undefined || title === undefined || !isTab(key) ? [] : [{ key, title }];
  }),
);
const t = messages.project;
/** RFC 0018 §4.2: the team's contact, a link only when https. */
const contact = computed(() => (props.project.contact == null ? undefined : contactOf(props.project.contact)));

/** The project as the session's list holds it: what « Utilise » and « Utilisé par » start from. */
const self = computed(() => props.projects?.find((p) => p.namespace === props.project.namespace && p.name === props.project.name));

type Kind = "ok" | "stale" | "attention";
const KIND: Record<Exclude<Mark, "none">, Kind> = { todo: "attention", watch: "stale", ok: "ok" };

/** A mark in pattern, word and hue; nothing judged is a word alone. */
function shown(m: Mark): { kind?: Kind; word: string } {
  return m === "none" ? { word: t.notJudged } : { kind: KIND[m], word: messages.projects.marks[m] };
}

/** The first thing to do or to watch, in words: the cell's second line. */
function firstFlag(checks: readonly ProjectCheck[]): string | undefined {
  const c = sortChecks(checks).find((x) => x.value === "todo" || x.value === "watch");
  return c === undefined ? undefined : phraseOf(c).text;
}

type Cell = { tab: Tab; label: string; restricted: boolean; kind?: Kind; word: string; detail?: string | undefined };

/**
 * The state band (RFC 0013 phase 3): the five dimensions, always in the
 * same order, all read with the project. Build and Exploitation are objects
 * of their own: one the viewer cannot read says « Réservé », not absent.
 */
const band = computed((): Cell[] => {
  const p = props.project;
  const judged = (tab: CoreTab, checks: readonly ProjectCheck[], restricted = false): Cell => ({ tab, label: messages.tabs[tab], restricted, ...shown(markOf(checks)), detail: firstFlag(checks) });
  const reserved = (tab: CoreTab): Cell => ({ tab, label: messages.tabs[tab], restricted: true, word: t.reservedWord, detail: t.reservedDetail });
  return [
    judged("code", codeChecks(p)),
    p.build ? judged("build", p.build.checks, true) : reserved("build"),
    judged("interfaces", interfaceChecks(p)),
    judged("deploiement", deployChecks(p)),
    p.operations
      ? { tab: "exploitation", label: messages.tabs.exploitation, restricted: true, word: p.operations.links.length > 0 ? t.supervised : t.notJudged }
      : reserved("exploitation"),
    // Read, so shown; a tab the viewer cannot read is not in `panels` (§6.4: 404, not « Réservé »).
    ...pluginTabs.value.map((x): Cell => ({ tab: x.key, label: x.title, restricted: true, word: t.notJudged })),
  ];
});

/** A band cell already at its address: the focus moves to its section. */
function again(tab: string): void {
  void nextTick(() => document.getElementById(`sec-${tab}`)?.focus());
}

/** The breadcrumb's state: refused or pending, else the worst of every check read. */
const overall = computed((): { kind: Kind; word: string } => {
  const p = props.project;
  if (p.ready !== true) {
    return { kind: "attention", word: p.ready === false ? messages.projects.refused : messages.projects.pending };
  }
  const s = shown(markOf(allChecks(p)));
  return { kind: s.kind ?? "ok", word: s.kind ? s.word : messages.projects.ready };
});

/** Every check read: the project's and its Build's. */
function allChecks(p: Project): Project["checks"] {
  return [...p.checks, ...(p.build?.checks ?? [])];
}

function codeChecks(p: Project): Project["checks"] {
  return p.checks.filter((c) => CODE_CHECKS.includes(c.name));
}

function interfaceChecks(p: Project): Project["checks"] {
  return p.checks.filter((c) => INTERFACE_CHECKS.includes(c.name));
}

function deployChecks(p: Project): Project["checks"] {
  return p.checks.filter((c) => !CODE_CHECKS.includes(c.name) && !INTERFACE_CHECKS.includes(c.name) && !OPERATIONS_CHECKS.includes(c.name));
}

/** RFC 0018 §4.5: the sentence only when the `runbook` check asks for one. */
function runbookMissing(p: Project): boolean {
  return p.checks.some((c) => c.name === "runbook" && c.value === "watch");
}

/** `1 à faire · 0 à surveiller · 2 bons`, unknown apart; what was read. */
function healthLine(p: Project): string {
  const checks = allChecks(p);
  if (checks.length === 0) {
    return messages.checks.none;
  }
  const c = countChecks(checks);
  return messages.checks.health(c.todo, c.watch, c.ok) + (c.unknown > 0 ? messages.checks.unknown(c.unknown) : "");
}

/** `Component · service · production`, what is known of it. */
function kindLine(p: Project): string {
  return ["Component", p.type, p.lifecycle].filter((x): x is string => typeof x === "string" && x !== "").join(" · ");
}
</script>

<template>
  <!-- RFC 0013 phase 3: the breadcrumb keeps the project's state on screen. -->
  <nav
    class="crumbs"
    :aria-label="t.crumbs"
  >
    <ol>
      <li><a :href="projectsHref()">{{ messages.navCatalogue }}</a></li>
      <li v-if="project.team">
        <a :href="projectsHref(project.team)">{{ messages.bay.team(project.team) }}</a>
      </li>
      <li>
        <a
          :href="projectHref(project.namespace, project.name)"
          aria-current="page"
        >{{ project.name }}</a>
      </li>
    </ol>
    <span class="state">
      <StateMatrix
        :kind="overall.kind"
        :word="overall.word"
      />
      <span
        v-if="project.ready === true"
        class="meta"
      >{{ healthLine(project) }}</span>
    </span>
  </nav>
  <h2 class="pixel name">
    {{ project.title ?? project.name }}
  </h2>

  <section
    v-if="project.ready !== true"
    class="refusal"
    aria-labelledby="refusal-title"
  >
    <StateMatrix
      kind="attention"
      :word="project.ready === false ? messages.projects.refused : messages.projects.pending"
    />
    <h3 id="refusal-title">
      {{ project.ready === false ? t.refusedTitle : t.pendingTitle }}
    </h3>
    <p v-if="project.ready === false">
      <code lang="en">{{ project.reason }}</code><span lang="en">: {{ project.message }}</span>
    </p>
    <p v-else>
      {{ t.pendingBody }}
    </p>
  </section>

  <template v-else>
    <p
      class="meta"
      lang="en"
    >
      {{ kindLine(project) }}
    </p>
    <p
      v-if="project.description"
      class="description"
    >
      {{ project.description }}
    </p>
    <dl class="facts">
      <div>
        <dt>{{ t.visibility }}</dt>
        <dd lang="en">
          {{ project.visibility }}
        </dd>
      </div>
      <div>
        <dt>{{ t.sharedWith }}</dt>
        <dd>{{ project.sharedWith.length > 0 ? project.sharedWith.join(", ") : t.nobody }}</dd>
      </div>
      <div v-if="contact">
        <dt>{{ t.contact }}</dt>
        <dd>
          <a
            v-if="contact.href"
            :href="contact.href"
            target="_blank"
            rel="noopener noreferrer"
            :aria-label="t.contactLabel(contact.text)"
          >{{ contact.text }}<DotIcon name="out" /></a>
          <template v-else>
            {{ contact.text }}
          </template>
        </dd>
      </div>
    </dl>

    <!-- The state band: each dimension read at the opening, a cell leads to its section. -->
    <ol
      class="band"
      :aria-label="t.band"
    >
      <li
        v-for="c in band"
        :key="c.tab"
      >
        <a
          :href="projectHref(project.namespace, project.name, c.tab)"
          @click="again(c.tab)"
        >
          <span class="dim">{{ c.label }}<template v-if="c.restricted"><DotIcon name="lock" /><span class="visually-hidden"> ({{ messages.tabs.restricted }})</span></template></span>
          <StateMatrix
            v-if="c.kind"
            :kind="c.kind"
            :word="c.word"
          />
          <span
            v-else
            class="word"
          >{{ c.word }}</span>
          <span
            v-if="c.detail"
            class="detail"
          >{{ c.detail }}</span>
        </a>
      </li>
    </ol>

    <section
      v-if="project.warnings.length > 0"
      class="warnings"
      aria-labelledby="warnings-title"
    >
      <h3 id="warnings-title">
        {{ t.warnings }}
      </h3>
      <ul>
        <li
          v-for="w in project.warnings"
          :key="w"
          lang="en"
        >
          {{ w }}
        </li>
      </ul>
    </section>

    <div class="sheet">
      <div class="sections">
        <section
          id="sec-code"
          tabindex="-1"
          aria-labelledby="code-title"
        >
          <h3 id="code-title">
            {{ messages.tabs.code }}
          </h3>
          <div class="table-wrap">
            <table>
              <caption>{{ t.locations }}</caption>
              <thead>
                <tr>
                  <th scope="col">
                    {{ t.colForge }}
                  </th>
                  <th scope="col">
                    {{ t.colSlug }}
                  </th>
                  <th scope="col">
                    {{ t.colVisibility }}
                  </th>
                  <th scope="col">
                    {{ t.colBranch }}
                  </th>
                  <th scope="col">
                    {{ t.colHead }}
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="l in project.locations"
                  :key="`${l.forge}:${l.slug}`"
                >
                  <td>{{ l.forge }}</td>
                  <th
                    scope="row"
                    class="slug"
                  >
                    <a
                      v-if="safeHref(l.url)"
                      :href="safeHref(l.url)"
                      target="_blank"
                      rel="noopener noreferrer"
                      :aria-label="t.repoLabel(l.slug, l.forge)"
                    >{{ l.slug }}<DotIcon name="out" /></a>
                    <template v-else>
                      {{ l.slug }}
                    </template>
                  </th>
                  <td
                    v-if="!l.confirmed"
                    colspan="3"
                    class="unconfirmed"
                  >
                    {{ t.unconfirmed }}
                  </td>
                  <template v-else>
                    <td lang="en">
                      {{ l.archived === true ? `${l.visibility ?? ""} · ${t.archived}` : l.visibility }}
                    </td>
                    <td>{{ l.defaultBranch }}</td>
                    <td>
                      <code>{{ shortCommit(l.head) }}</code>
                      <!-- The head is what lags: the note sits with it, not in the row header. -->
                      <span
                        v-if="mirrorNote(l)"
                        class="mirror"
                        :class="{ behind: l.behind }"
                      >{{ mirrorNote(l) }}</span>
                    </td>
                  </template>
                </tr>
              </tbody>
            </table>
          </div>

          <div>
            <h4 id="tech-title">
              {{ messages.tech.title }}
            </h4>
            <p v-if="project.technologies.length === 0">
              {{ messages.tech.none }}
            </p>
            <div
              v-else
              class="table-wrap"
            >
              <table>
                <caption class="visually-hidden">
                  {{ messages.tech.title }}
                </caption>
                <thead>
                  <tr>
                    <th scope="col">
                      {{ messages.tech.colName }}
                    </th>
                    <th scope="col">
                      {{ messages.tech.colVersion }}
                    </th>
                    <th
                      v-if="project.eolShown"
                      scope="col"
                    >
                      {{ messages.tech.colSupport }}
                    </th>
                    <th scope="col">
                      {{ messages.tech.colSource }}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="(x, i) in project.technologies"
                    :key="`${x.source}:${x.name}:${String(i)}`"
                  >
                    <th
                      scope="row"
                      class="slug"
                    >
                      {{ x.name }}
                    </th>
                    <td class="slug">
                      <code>{{ x.version }}</code>
                      <span
                        v-if="versionNote(x)"
                        class="mirror behind"
                      >{{ versionNote(x) }}</span>
                    </td>
                    <td v-if="project.eolShown">
                      <!-- Three Channel: pattern, word and hue for an end of life. -->
                      <StateMatrix
                        v-if="supportNote(x).eol"
                        kind="attention"
                        :word="supportNote(x).text"
                      />
                      <template v-else>
                        {{ supportNote(x).text }}
                      </template>
                    </td>
                    <td><code>{{ x.path ?? x.source }}</code></td>
                  </tr>
                </tbody>
              </table>
            </div>
            <p
              v-if="project.eolShown"
              class="credit"
            >
              {{ messages.tech.credit }}
              <a
                href="https://endoflife.date"
                target="_blank"
                rel="noopener noreferrer"
              >{{ messages.tech.creditLink }}</a>
            </p>
          </div>

          <div
            v-if="codeChecks(project).length > 0"
          >
            <h4 id="code-checks-title">
              {{ messages.deploy.checks }}
            </h4>
            <CheckList :checks="codeChecks(project)" />
          </div>
        </section>

        <section
          id="sec-build"
          tabindex="-1"
          aria-labelledby="build-title"
        >
          <BuildTab
            v-if="project.build"
            :build="project.build"
          />
          <template v-else>
            <h3 id="build-title">
              {{ messages.tabs.build }}
            </h3>
            <p class="refused">
              {{ t.reserved }}
            </p>
          </template>
        </section>

        <section
          id="sec-interfaces"
          tabindex="-1"
          aria-labelledby="interfaces-title"
        >
          <InterfacesTab
            :project="project"
            :checks="interfaceChecks(project)"
          />
        </section>

        <section
          id="sec-deploiement"
          tabindex="-1"
          aria-labelledby="deploy-title"
        >
          <h3 id="deploy-title">
            {{ messages.deploy.title }}
          </h3>
          <p v-if="project.deployments.length === 0">
            {{ messages.deploy.none }}
          </p>
          <div
            v-else
            class="table-wrap"
          >
            <table>
              <caption class="visually-hidden">
                {{ messages.deploy.title }}
              </caption>
              <thead>
                <tr>
                  <th scope="col">
                    {{ messages.deploy.colApp }}
                  </th>
                  <th scope="col">
                    {{ messages.deploy.colSource }}
                  </th>
                  <th scope="col">
                    {{ messages.deploy.colSync }}
                  </th>
                  <th scope="col">
                    {{ messages.deploy.colHealth }}
                  </th>
                  <th scope="col">
                    {{ messages.deploy.colVersion }}
                  </th>
                  <th scope="col">
                    {{ messages.deploy.colState }}
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="d in project.deployments"
                  :key="`${d.source}/${d.name}`"
                >
                  <th
                    scope="row"
                    class="slug"
                  >
                    <a
                      v-if="safeHref(d.link)"
                      :href="safeHref(d.link)"
                      target="_blank"
                      rel="noopener noreferrer"
                      :aria-label="messages.deploy.linkLabel(d.name)"
                    >{{ d.name }}<DotIcon name="out" /></a>
                    <template v-else>
                      {{ d.name }}
                    </template>
                  </th>
                  <td>
                    {{ messages.deploy.source(d.source) }}
                  </td>
                  <td :lang="d.sync ? 'en' : undefined">
                    {{ d.sync ?? (d.source === "argocd" ? messages.bricks.unknown : messages.deploy.noSync) }}
                  </td>
                  <td :lang="d.health ? 'en' : undefined">
                    {{ d.health ?? messages.bricks.unknown }}
                  </td>
                  <td>
                    <code v-if="deployedShown(d)">{{ messages.deploy.version(deployedShown(d) ?? "", d.via ?? undefined) }}</code>
                    <span
                      v-else-if="!d.state"
                      class="meta"
                    ><span aria-hidden="true">—</span><span class="visually-hidden">{{ messages.deployments.noVersion }}</span></span>
                    <span
                      v-if="d.state"
                      class="meta"
                    >{{ d.deployedAt ? messages.deploy.deployedAt(formatDate(d.deployedAt)) : messages.deploy.neverDeployed }}</span>
                  </td>
                  <td>
                    <span :class="{ behind: d.state === 'behind' }">{{ deployState(d) }}</span>
                    <span
                      v-if="d.mixed"
                      class="meta"
                    >{{ messages.deploy.mixed }}</span>
                    <a
                      v-if="d.state === 'behind' && deployedShown(d) && safeHref(d.compareUrl)"
                      class="meta"
                      :href="safeHref(d.compareUrl)"
                      target="_blank"
                      rel="noopener noreferrer"
                      :aria-label="messages.deploy.compareLabel(deployedShown(d) ?? '', d.pinned ? undefined : d.trackedRef ?? undefined, d.name)"
                    >{{ messages.deploy.compare(deployedShown(d) ?? "", d.pinned ? undefined : d.trackedRef ?? undefined) }}<DotIcon name="out" /></a>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <p
            v-if="project.facetsOmitted"
            class="meta"
          >
            {{ messages.deploy.omitted(project.facetsOmitted.total, project.facetsOmitted.total === project.facetsOmitted.upToDate) }}
          </p>
          <div
            v-if="deployChecks(project).length > 0"
          >
            <h4 id="deploy-checks-title">
              {{ messages.deploy.checks }}
            </h4>
            <CheckList :checks="deployChecks(project)" />
          </div>
        </section>

        <section
          id="sec-exploitation"
          tabindex="-1"
          aria-labelledby="operations-title"
        >
          <OperationsTab
            :operations="project.operations"
            :name="project.title ?? project.name"
            :team="project.team"
            :contact="project.contact"
            :runbook="project.runbook"
            :runbook-missing="runbookMissing(project)"
          />
        </section>

        <section
          v-for="x in pluginTabs"
          :id="`sec-${x.key}`"
          :key="x.key"
          tabindex="-1"
          :aria-labelledby="`panel-${x.key}-title`"
        >
          <PanelTab
            :namespace="project.namespace"
            :name="project.name"
            :tab-key="x.key"
            :title="x.title"
            :checks="project.checks"
          />
        </section>
      </div>

      <!-- Objets liés (RFC 0013 question 6): five slots; one without data is not shown.
           « Utilise » and « Utilisé par » come from RFC 0014; workspaces have none yet. -->
      <aside
        class="related"
        aria-labelledby="related-title"
      >
        <h3 id="related-title">
          {{ t.related }}
        </h3>
        <div
          v-if="project.team"
        >
          <h4 id="rel-team">
            <a :href="projectsHref(project.team)">{{ messages.bay.team(project.team) }}</a>
          </h4>
          <a
            class="todo-link"
            :href="todoHref(project.team)"
          >{{ messages.todo.link(project.team) }}</a>
        </div>
        <!-- RFC 0015 §4.2: the graph centred on this project. -->
        <p
          v-if="project.ready === true"
          class="see-graph"
        >
          <a :href="egoHref('project', project.namespace, project.name)">{{ messages.graph.seeGraph }}</a>
        </p>
        <RelatedUses
          :self="self"
          :team="project.team"
          :projects="projects ?? []"
          :bricks="bricks ?? []"
        />
        <div
          v-if="project.links.length > 0"
        >
          <h4 id="rel-links">
            {{ t.links }} <span class="count">{{ project.links.length }}</span>
          </h4>
          <ul class="links">
            <li
              v-for="l in project.links"
              :key="l.url"
            >
              <a
                v-if="safeHref(l.url)"
                :href="safeHref(l.url)"
                target="_blank"
                rel="noopener noreferrer"
                :aria-label="t.linkLabel(l.title ?? l.url)"
              >{{ l.title ?? l.url }}<DotIcon name="out" /></a>
              <template v-else>
                {{ l.title ?? l.url }}
              </template>
            </li>
          </ul>
        </div>
      </aside>
    </div>
  </template>
</template>

<style scoped>
.name { font-size: var(--t-px-md); font-weight: 700; margin: 0 0 var(--s3); overflow-wrap: anywhere; }
.description { max-width: 72ch; margin: 0 0 var(--s4); }
h3, h4 {
  font-size: var(--t-meta);
  font-weight: 400;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  margin: var(--s5) 0 var(--s2);
}
.refusal {
  padding: var(--s3) 0;
  border-top: 1px solid var(--copper);
  border-bottom: 1px solid var(--copper);
}
.refusal h3 { color: var(--copper); }
.refusal p { margin: 0; max-width: 72ch; overflow-wrap: anywhere; }
.facts { display: flex; flex-wrap: wrap; gap: var(--s5); margin: 0 0 var(--s5); }
.facts div { min-width: 0; }
.facts dt {
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
}
.facts dd { margin: 0; overflow-wrap: anywhere; }
.todo-link { display: block; font-size: var(--t-meta); }
.links { padding-left: 0; list-style: none; }
/* Sticky: the project's state stays on screen while the sections scroll (§6.P.6). */
.crumbs {
  position: sticky;
  top: 0;
  z-index: 1;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--s3);
  margin: calc(-1 * var(--s5)) 0 var(--s4);
  padding: var(--s3) 0;
  background: var(--ground);
  border-bottom: 1px dashed var(--rule-soft);
}
.crumbs ol { display: flex; flex-wrap: wrap; gap: var(--s2); list-style: none; margin: 0; padding: 0; font-size: var(--t-meta); }
.crumbs li + li::before { content: "/"; margin-right: var(--s2); color: var(--ink-dim); }
.crumbs a { color: var(--ink-dim); }
.crumbs a[aria-current] { color: var(--ink); text-decoration: none; }
.crumbs .state { display: flex; flex-wrap: wrap; gap: var(--s3); align-items: baseline; }
.band {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  list-style: none;
  margin: 0 0 var(--s4);
  padding: 0;
  border: 1px solid var(--rule-strong);
}
.band li { border-right: 1px solid var(--rule-soft); min-width: 0; }
.band li:last-child { border-right: 0; }
.band a { display: flex; flex-direction: column; gap: var(--s2); height: 100%; padding: var(--s3); color: var(--ink); text-decoration: none; }
.band a:hover { background: var(--ground-raised); }
.band .dim { font-size: var(--t-meta); letter-spacing: 0.14em; text-transform: uppercase; color: var(--ink-dim); }
.band .word { font-size: var(--t-meta); letter-spacing: 0.1em; text-transform: uppercase; color: var(--ink-dim); }
.band .detail { font-size: var(--t-meta); color: var(--ink-dim); overflow-wrap: anywhere; }
.sheet { display: grid; grid-template-columns: minmax(0, 1fr) minmax(220px, 300px); gap: var(--s6); align-items: start; }
.sections > section:focus { outline: none; }
.sections > section:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
.sections > section > h3:first-child, .sections > section > :deep(section > h3:first-child) {
  font-family: var(--face-display);
  font-size: var(--t-px-sm);
  letter-spacing: 0.04em;
  text-transform: none;
  color: var(--ink);
  padding-bottom: var(--s2);
  border-bottom: 1px solid var(--rule-strong);
}
.related { border-left: 1px dashed var(--rule-soft); padding-left: var(--s5); }
.related h3 { margin-top: 0; }
.related > div { padding: var(--s3) 0; border-bottom: 1px dashed var(--rule-soft); }
.related h4 { margin: 0 0 var(--s2); color: var(--ink); }
.related .count { color: var(--ink-dim); }
.see-graph { margin: 0 0 var(--s3); font-size: var(--t-meta); }
@media (max-width: 1024px) {
  .sheet { grid-template-columns: minmax(0, 1fr); }
  .related { border-left: 0; padding-left: 0; }
}
.table-wrap { overflow-x: auto; overscroll-behavior-x: contain; max-width: 100%; }
table { width: 100%; border-collapse: collapse; font-size: var(--t-row); }
caption {
  text-align: left;
  font-size: var(--t-meta);
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-dim);
  padding-bottom: var(--s2);
}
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
.unconfirmed { color: var(--copper); }
.mirror { display: block; font-size: var(--t-meta); color: var(--ink-dim); }
.mirror.behind { color: var(--copper); }
/* RFC 0017: the word says the state; copper only doubles it. */
td .behind { color: var(--copper); }
td .meta { display: block; }
.warnings li { color: var(--copper); }
.refused { color: var(--copper); }
.credit { font-size: var(--t-meta); color: var(--ink-dim); margin: var(--s2) 0 0; }
ul { margin: 0; padding-left: var(--s5); }
</style>
