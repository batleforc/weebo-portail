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
import type { Project } from "../client";
import { safeHref } from "../bricks";
import { CODE_CHECKS, INTERFACE_CHECKS, countChecks } from "../health";
import { messages } from "../messages";
import { mirrorNote, shortCommit, supportNote, versionNote } from "../projects";
import { projectHref, todoHref, type Tab } from "../route";
import BuildTab from "./BuildTab.vue";
import CheckList from "./CheckList.vue";
import InterfacesTab from "./InterfacesTab.vue";
import OperationsTab from "./OperationsTab.vue";
import StateMatrix from "./StateMatrix.vue";

defineProps<{ project: Project; tab: Tab }>();
const t = messages.project;

/** Always in the same order; a tab one cannot read is absent. */
function tabsOf(p: Project): Tab[] {
  const all: [Tab, boolean][] = [
    ["code", true],
    ["build", p.build != null],
    ["interfaces", true],
    ["deploiement", true],
    ["exploitation", p.operations != null],
  ];
  return all.filter(([, shown]) => shown).map(([k]) => k);
}

/** Build and Exploitation are objects of their own, not read by everyone. */
function restricted(k: Tab): boolean {
  return k === "build" || k === "exploitation";
}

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
  return p.checks.filter((c) => !CODE_CHECKS.includes(c.name) && !INTERFACE_CHECKS.includes(c.name));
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
  <p class="back">
    <a href="#/projets">{{ t.back }}</a>
  </p>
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
        <dt>{{ t.team }}</dt>
        <dd>
          {{ project.team }}
          <a
            v-if="project.team"
            class="todo-link"
            :href="todoHref(project.team)"
          >{{ messages.todo.link(project.team) }}</a>
        </dd>
      </div>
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
      <div>
        <dt>{{ t.health }}</dt>
        <dd>{{ healthLine(project) }}</dd>
      </div>
    </dl>

    <nav
      class="tabs"
      :aria-label="messages.tabs.label"
    >
      <a
        v-for="k in tabsOf(project)"
        :key="k"
        class="tab"
        :class="{ current: tab === k }"
        :href="projectHref(project.namespace, project.name, k)"
        :aria-current="tab === k ? 'page' : undefined"
      >{{ messages.tabs[k] }}<template v-if="restricted(k)"><span aria-hidden="true"> 🔒</span><span class="visually-hidden"> ({{ messages.tabs.restricted }})</span></template></a>
    </nav>

    <BuildTab
      v-if="tab === 'build' && project.build"
      :build="project.build"
    />
    <p
      v-else-if="tab === 'build'"
      class="refused"
    >
      {{ messages.notFound.body }}
    </p>

    <OperationsTab
      v-else-if="tab === 'exploitation' && project.operations"
      :operations="project.operations"
      :name="project.title ?? project.name"
    />
    <p
      v-else-if="tab === 'exploitation'"
      class="refused"
    >
      {{ messages.notFound.body }}
    </p>

    <InterfacesTab
      v-else-if="tab === 'interfaces'"
      :project="project"
      :checks="interfaceChecks(project)"
    />

    <section
      v-else-if="tab === 'deploiement'"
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
                >{{ d.name }}<span aria-hidden="true"> ↗</span></a>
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
            </tr>
          </tbody>
        </table>
      </div>
      <section
        v-if="deployChecks(project).length > 0"
        aria-labelledby="checks-title"
      >
        <h4 id="checks-title">
          {{ messages.deploy.checks }}
        </h4>
        <CheckList :checks="deployChecks(project)" />
      </section>
    </section>

    <template v-else>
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
                >{{ l.slug }}<span aria-hidden="true"> ↗</span></a>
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

      <section aria-labelledby="tech-title">
        <h3 id="tech-title">
          {{ messages.tech.title }}
        </h3>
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
                <td><code>{{ x.source }}</code></td>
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
      </section>

      <section
        v-if="codeChecks(project).length > 0"
        aria-labelledby="code-checks-title"
      >
        <h3 id="code-checks-title">
          {{ messages.deploy.checks }}
        </h3>
        <CheckList :checks="codeChecks(project)" />
      </section>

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

      <section
        v-if="project.links.length > 0"
        aria-labelledby="links-title"
      >
        <h3 id="links-title">
          {{ t.links }}
        </h3>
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
            >{{ l.title ?? l.url }}<span aria-hidden="true"> ↗</span></a>
            <template v-else>
              {{ l.title ?? l.url }}
            </template>
          </li>
        </ul>
      </section>
    </template>
  </template>
</template>

<style scoped>
.back { margin: 0 0 var(--s4); }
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
.tabs { display: flex; flex-wrap: wrap; border: 1px solid var(--rule-strong); width: fit-content; margin: 0 0 var(--s4); }
.tab {
  padding: var(--s2) var(--s3);
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-decoration: none;
}
.tab.current { background: var(--ink); color: var(--ground); font-weight: 700; }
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
.warnings li { color: var(--copper); }
.refused { color: var(--copper); }
.credit { font-size: var(--t-meta); color: var(--ink-dim); margin: var(--s2) 0 0; }
ul { margin: 0; padding-left: var(--s5); }
</style>
