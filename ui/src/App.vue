<script setup lang="ts">
// The portal (RFC 0007 §4.5): who is signed in; the home page (RFC 0009:
// « Mes workspaces » when the dashboard is on, else the bricks); the
// Briques page, the Projets page and a project's card; a workspace's card; the "stale" banner from the index
// heartbeat; every refusal as a panel.
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch, watchEffect } from "vue";
import type { Brick, BrickDetail, Daily, Freshness, HomeBlocks as Blocks, Identity, Me, Project, ProjectSummary, TeamTodo, WorkspaceDetail, WorkspaceList } from "./client";
import {
  fetchBrick,
  fetchBrickPages,
  fetchBricks,
  fetchDaily,
  fetchHome,
  fetchIdentity,
  fetchMe,
  fetchProject,
  fetchProjects,
  fetchTeamTodo,
  fetchWorkspace,
  fetchWorkspaces,
  signOut,
  type Failure,
} from "./api";
import BrickCard from "./components/BrickCard.vue";
import BricksTable from "./components/BricksTable.vue";
import CommandBar, { type Entry } from "./components/CommandBar.vue";
import DeploymentsPage from "./components/DeploymentsPage.vue";
import DailyBand from "./components/DailyBand.vue";
import EgoGraph from "./components/EgoGraph.vue";
import GraphPage from "./components/GraphPage.vue";
import HomePage from "./components/HomePage.vue";
import ProjectCard from "./components/ProjectCard.vue";
import ProjectsTable from "./components/ProjectsTable.vue";
import SheetBay from "./components/SheetBay.vue";
import StateMatrix from "./components/StateMatrix.vue";
import MePage from "./components/MePage.vue";
import TodoPage from "./components/TodoPage.vue";
import ThemeMenu from "./components/ThemeMenu.vue";
import WorkspaceCard from "./components/WorkspaceCard.vue";
import WorkspacesTable from "./components/WorkspacesTable.vue";
import { teamsOf } from "./catalogue";
import { alertRows, queueOf } from "./queue";
import { formatDate, messages as m } from "./messages";
import { brickHref, parseRoute, projectHref, projectsHref, signInHref, workspaceHref } from "./route";
import { currentAddress, interceptLinks, rewriteLegacyHash } from "./navigation";

// Reached by self-service users only: kept out of the main bundle.
const SelfServicePage = defineAsyncComponent(() => import("./components/SelfServicePage.vue"));

type Phase = "loading" | "ready" | Failure;

const phase = ref<Phase>("loading");
const me = ref<Me>();
const bricks = ref<Brick[]>([]);
const freshness = ref<Freshness>();
const next = ref<string>();
const loadingMore = ref(false);
const announce = ref("");
// RFC 0015 §4.2: an old `#/…` link becomes its path before anything is read.
rewriteLegacyHash();
const route = ref(parseRoute(currentAddress()));
const projects = ref<ProjectSummary[]>([]);
const truncated = ref(false);
/** The Déploiements page read 5 pages of bricks and there were more. */
const deployBricksMore = ref(false);
const project = ref<Project>();
const todo = ref<TeamTodo>();
const identity = ref<Identity>();
const workspaces = ref<WorkspaceList>();
const workspace = ref<WorkspaceDetail>();
const brick = ref<BrickDetail>();
const home = ref<Blocks>();
// « Mon périmètre » (RFC 0013 phase 2): `undefined` is a list it could not read.
const homeProjects = ref<ProjectSummary[]>();
const homeBricks = ref<Brick[]>();
const queue = computed(() => (workspaces.value === undefined ? [] : queueOf(workspaces.value.items, home.value, m.dashboard.state.failed)));
const platformQueue = computed(() => alertRows(home.value, true));
const daily = ref<Daily>();
// The bay's collections (RFC 0013): read once when the session is known,
// then kept by the page that lists them. `undefined`: not read, shown « — ».
const bayProjects = ref<ProjectSummary[]>();
const bayBricks = ref<number>();
// The bricks a page read, to resolve `resource:` relations (RFC 0014).
// shortcut: a card resolves against the pages already read (the first,
// or the Graphe page's 5); read more for it if a brick is ever missed.
const bayBrickItems = ref<Brick[]>([]);
// The Graphe page's: up to 5 pages (§4.2); `undefined`: unreadable.
const graphBricks = ref<Brick[]>();
const knownBricks = computed(() => [...bricks.value, ...(homeBricks.value ?? []), ...bayBrickItems.value, ...(graphBricks.value ?? [])]);
const bayBricksMore = ref(false);
const bayWorkspaces = ref<number>();
const bayBlocking = ref<number>();
const bayTeams = computed(() => teamsOf(bayProjects.value ?? []));

/** Every collection but the one the current page reads itself; a failure leaves its count unknown. */
async function loadCollections(): Promise<void> {
  const page = route.value.page;
  const dashboard = me.value?.dashboard === true;
  try {
    // The home page reads all three itself when the dashboard is on, the bricks when it is off.
    const [ps, bs, ws] = await Promise.all([
      page === "projects" || (page === "home" && dashboard) ? undefined : fetchProjects(),
      page === "bricks" || page === "home" ? undefined : fetchBricks(),
      !dashboard || page === "home" || page === "workspaces" ? undefined : fetchWorkspaces(),
    ]);
    if (ps?.ok === true) {
      bayProjects.value = ps.value.items;
    }
    if (bs?.ok === true) {
      bayBrickItems.value = bs.value.items;
      bayBricks.value = bs.value.items.length;
      bayBricksMore.value = bs.value.next != null;
    }
    if (ws?.ok === true) {
      bayWorkspaces.value = ws.value.items.length;
    }
  } catch {
    // The page says what failed; the bay only keeps « — ».
  }
}

/** The band and the meme never stop a page: unreadable, they are not shown. */
async function loadDaily(): Promise<void> {
  try {
    const r = await fetchDaily();
    daily.value = r.ok ? r.value : undefined;
  } catch {
    daily.value = undefined;
  }
}

/** « Aller à… »: everything this viewer can read, read once on first focus. */
async function commandEntries(): Promise<Entry[]> {
  const [ps, bs, ws] = await Promise.all([
    // Already read for the bay: not read again.
    bayProjects.value !== undefined ? Promise.resolve({ ok: true as const, value: { items: bayProjects.value } }) : fetchProjects(),
    homeBricks.value !== undefined ? Promise.resolve({ ok: true as const, value: { items: homeBricks.value } }) : fetchBricks(),
    // Already read by the home page: not read again.
    workspaces.value !== undefined
      ? Promise.resolve({ ok: true as const, value: workspaces.value })
      : me.value?.dashboard === true
        ? fetchWorkspaces()
        : Promise.resolve(undefined),
  ]);
  const entries: Entry[] = [];
  if (ps.ok) {
    for (const p of ps.value.items) {
      entries.push({ kind: "project", label: p.title ?? p.name, detail: `${p.namespace}/${p.name}`, href: projectHref(p.namespace, p.name) });
    }
  }
  if (ws?.ok) {
    for (const w of ws.value.items) {
      entries.push({ kind: "workspace", label: w.name, detail: m.dashboard.state[w.state], href: workspaceHref(w.name) });
    }
  }
  if (bs.ok) {
    for (const b of bs.value.items) {
      entries.push({ kind: "brick", label: b.title, detail: b.owner, href: brickHref(b.namespace, b.name) });
    }
  }
  return entries;
}

/** The dashboard's pages: the home page when it is on, a workspace's card. */
const onDashboard = computed(
  () => route.value.page === "workspace" || (route.value.page === "home" && me.value?.dashboard === true),
);
/** The catalogue (RFC 0013): projects, bricks, workspaces, a team's to-do, and their sheets. */
const onCatalogue = computed(
  () => route.value.page === "projects" || route.value.page === "graph" || route.value.page === "egoGraph" || route.value.page === "deployments" || route.value.page === "project" || route.value.page === "todo" || route.value.page === "workspaces" || onBricks.value,
);
/** The bricks: their page, or the home page when the dashboard is off. */
const onBricks = computed(
  () => route.value.page === "bricks" || route.value.page === "brick" || (route.value.page === "home" && me.value?.dashboard !== true),
);

const pageTitle = computed(() => {
  switch (route.value.page) {
    case "home":
      return me.value?.dashboard === true ? m.home.title : m.bricks.title;
    case "workspaces":
      return m.dashboard.title;
    case "workspace":
      return route.value.name;
    case "bricks":
      return m.bricks.title;
    case "brick":
      return brick.value?.brick.title ?? route.value.name;
    case "projects":
      return route.value.team === undefined ? m.projects.title : `${m.projects.title} · ${m.bay.team(route.value.team)}`;
    case "project":
      return project.value?.title ?? route.value.name;
    case "todo":
      return m.todo.title(route.value.team);
    case "graph":
      return route.value.group === undefined ? m.graph.title : `${m.graph.title} · ${route.value.group}`;
    case "egoGraph":
      return `${m.graph.title} · ${route.value.name}`;
    case "deployments":
      return m.deployments.title;
    case "selfService":
      return m.selfService.title;
    case "me":
      return m.account.title;
    case "notFound":
      return m.notFound.title;
  }
});

// Set by /auth/callback when the issuer or the exchange refused.
const login = new URLSearchParams(window.location.search).get("login");
const loginPanel = computed(() => {
  if (login === "denied") {
    return m.denied;
  }
  if (login === "error") {
    return m.loginError;
  }
  return m.signedOut;
});

const failurePanel = computed(() => {
  switch (phase.value) {
    case "notFound":
      return m.notFound;
    case "unavailable":
      return onDashboard.value || route.value.page === "workspaces" ? m.dashboard.unavailable : m.unavailable;
    case "internal":
      return m.internal;
    case "loading":
    case "ready":
    case "signedOut":
      return undefined;
  }
});

const updatedAt = computed(() => freshness.value?.updatedAt ?? undefined);

// The tab says what the page says (refusals included).
watchEffect(() => {
  const panel = phase.value === "signedOut" ? loginPanel.value : failurePanel.value;
  document.title = `${panel?.title ?? pageTitle.value} · ${m.brand}`;
});

/** Where the address points inside a page: « Ce qui bloque », a card's section (RFC 0013). */
function anchorOf(r: typeof route.value): string | undefined {
  if (r.page === "home" && r.at === "bloque") {
    return "bloque";
  }
  if ((r.page === "project" && r.tab !== "code") || (r.page === "brick" && r.tab !== "deploiement")) {
    return `sec-${r.tab}`;
  }
  return undefined;
}

/** The button that had focus is gone: land on the page's content, or where the address points. */
async function focusMain(): Promise<void> {
  await nextTick();
  const id = anchorOf(route.value);
  const at = id === undefined ? null : document.getElementById(id);
  (at ?? document.getElementById("main"))?.focus();
}

async function load(refocus = false): Promise<void> {
  phase.value = "loading";
  try {
    await fetchAll();
  } finally {
    if (refocus || anchorOf(route.value) !== undefined) {
      await focusMain();
    }
  }
}

// A session refused on any read is over: the next load asks who again.
watch(phase, (p) => {
  if (p === "signedOut") {
    me.value = undefined;
  }
});

// A page left before its answer came must not overwrite the next one.
let generation = 0;

async function fetchAll(): Promise<void> {
  generation += 1;
  const mine = generation;
  const current = (): boolean => mine === generation;
  try {
    // Known already (a hash change): the next read says if the session ended.
    if (me.value === undefined) {
      const who = await fetchMe();
      if (!who.ok) {
        phase.value = who.failure;
        return;
      }
      me.value = who.value;
      void loadDaily();
      void loadCollections();
    }
    const r = route.value;
    if (r.page === "projects") {
      const page = await fetchProjects();
      if (!current()) {
        return;
      }
      if (!page.ok) {
        phase.value = page.failure;
        return;
      }
      projects.value = page.value.items;
      bayProjects.value = page.value.items;
      truncated.value = page.value.truncated;
      freshness.value = page.value.catalog;
    } else if (r.page === "graph" || r.page === "egoGraph") {
      // RFC 0014 §4.2: the projects and up to 5 pages of bricks; RFC 0016: the
      // viewer's workspaces when the dashboard is on. Unreadable bricks or
      // workspaces never stop the page.
      const [page, bs, ws] = await Promise.all([fetchProjects(), fetchBrickPages(), me.value.dashboard ? fetchWorkspaces() : Promise.resolve(undefined)]);
      if (!current()) {
        return;
      }
      if (!page.ok) {
        phase.value = page.failure;
        return;
      }
      projects.value = page.value.items;
      bayProjects.value = page.value.items;
      truncated.value = page.value.truncated;
      freshness.value = page.value.catalog;
      graphBricks.value = bs.ok ? bs.value.items : undefined;
      if (ws?.ok === true) {
        workspaces.value = ws.value;
      }
    } else if (r.page === "deployments") {
      // RFC 0017 T8: the same lists as the Graphe page, read with the person's
      // token; the page assembles them and reads nothing of its own.
      const [page, bs] = await Promise.all([fetchProjects(), fetchBrickPages()]);
      if (!current()) {
        return;
      }
      if (!page.ok) {
        phase.value = page.failure;
        return;
      }
      projects.value = page.value.items;
      bayProjects.value = page.value.items;
      truncated.value = page.value.truncated;
      freshness.value = page.value.catalog;
      graphBricks.value = bs.ok ? bs.value.items : undefined;
      deployBricksMore.value = bs.ok && bs.value.more;
    } else if (r.page === "project") {
      const card = await fetchProject(r.namespace, r.name);
      if (!current()) {
        return;
      }
      if (!card.ok) {
        phase.value = card.failure;
        return;
      }
      project.value = card.value;
    } else if (r.page === "workspace") {
      const card = await fetchWorkspace(r.name);
      if (!current()) {
        return;
      }
      if (!card.ok) {
        phase.value = card.failure;
        return;
      }
      workspace.value = card.value;
    } else if (r.page === "brick") {
      const card = await fetchBrick(r.namespace, r.name);
      if (!current()) {
        return;
      }
      if (!card.ok) {
        phase.value = card.failure;
        return;
      }
      brick.value = card.value;
    } else if (r.page === "home" && me.value.dashboard) {
      const [list, blocks, ps, bs] = await Promise.all([fetchWorkspaces(), fetchHome(), fetchProjects(), fetchBricks()]);
      if (!current()) {
        return;
      }
      if (!list.ok) {
        phase.value = list.failure;
        return;
      }
      workspaces.value = list.value;
      bayWorkspaces.value = list.value.items.length;
      // The other lists never stop the page: unreadable, their section says so.
      home.value = blocks.ok ? blocks.value : undefined;
      homeProjects.value = ps.ok ? ps.value.items : undefined;
      homeBricks.value = bs.ok ? bs.value.items : undefined;
      if (ps.ok) {
        bayProjects.value = ps.value.items;
        freshness.value = ps.value.catalog;
      }
      if (bs.ok) {
        bayBricks.value = bs.value.items.length;
        bayBricksMore.value = bs.value.next != null;
      }
      bayBlocking.value = queue.value.length;
    } else if (r.page === "workspaces") {
      // Without the dashboard there is no workspace to read: no call, a 404 panel.
      if (!me.value.dashboard) {
        phase.value = "notFound";
        return;
      }
      const list = await fetchWorkspaces();
      if (!current()) {
        return;
      }
      if (!list.ok) {
        phase.value = list.failure;
        return;
      }
      workspaces.value = list.value;
      bayWorkspaces.value = list.value.items.length;
    } else if (r.page === "me") {
      const who = await fetchIdentity();
      if (!current()) {
        return;
      }
      if (!who.ok) {
        phase.value = who.failure;
        return;
      }
      identity.value = who.value;
    } else if (r.page === "selfService") {
      // The page reads its offers itself: nothing to read here.
    } else if (r.page === "notFound") {
      // RFC 0015 §4.2: an address out of the grammar says so, it never opens another page.
      phase.value = "notFound";
      return;
    } else if (r.page === "todo") {
      const page = await fetchTeamTodo(r.team);
      if (!current()) {
        return;
      }
      if (!page.ok) {
        phase.value = page.failure;
        return;
      }
      todo.value = page.value;
      freshness.value = page.value.catalog;
    } else {
      const page = await fetchBricks();
      if (!current()) {
        return;
      }
      if (!page.ok) {
        phase.value = page.failure;
        return;
      }
      bricks.value = page.value.items;
      bayBricks.value = page.value.items.length;
      bayBricksMore.value = page.value.next != null;
      freshness.value = page.value.catalog ?? undefined;
      next.value = page.value.next ?? undefined;
    }
    phase.value = "ready";
  } catch {
    phase.value = "unavailable";
  }
}

function onRoute(): void {
  const was = route.value;
  route.value = parseRoute(currentAddress());
  // Another section of the same card: nothing to read again, the focus goes there (its first one included).
  const r = route.value;
  const section =
    (r.page === "project" && was.page === "project" && r.namespace === was.namespace && r.name === was.name && project.value !== undefined) ||
    (r.page === "brick" && was.page === "brick" && r.namespace === was.namespace && r.name === was.name && brick.value !== undefined)
      ? `sec-${r.tab}`
      : undefined;
  if (section !== undefined) {
    void nextTick(() => document.getElementById(section)?.focus());
    return;
  }
  // The home page, at « Ce qui bloque » or back: nothing to read again.
  if (r.page === "home" && was.page === "home" && phase.value === "ready") {
    void focusMain();
    return;
  }
  // From the home page to the workspaces facet: the list was just read.
  if (r.page === "workspaces" && was.page === "home" && workspaces.value !== undefined && phase.value === "ready") {
    void focusMain();
    return;
  }
  // Between graph views: nothing to read again (RFC 0015 §6.1). Another view or
  // grouping of the same page keeps the focus on its control; another centre
  // replaced the node that had it, so the focus goes to the content.
  const graphs = ["graph", "egoGraph"];
  if (graphs.includes(r.page) && graphs.includes(was.page) && phase.value === "ready") {
    const recentred = r.page === "egoGraph" && (was.page !== "egoGraph" || r.kind !== was.kind || r.namespace !== was.namespace || r.name !== was.name);
    if (recentred || r.page !== was.page) {
      void focusMain();
    } else {
      // A link of the drawing or of the filter that went with the view: its focus goes to the content.
      void nextTick(() => {
        const at = document.activeElement;
        if (at === null || at === document.body || !at.isConnected) {
          void focusMain();
        }
      });
    }
    return;
  }
  // The same list, another team of it: nothing to read again.
  if (r.page === "projects" && was.page === "projects" && phase.value === "ready") {
    void focusMain();
    return;
  }
  // Between the offers and an offer's form: the chosen team stays.
  if (r.page === "selfService" && was.page === "selfService" && phase.value === "ready") {
    void focusMain();
    return;
  }
  brick.value = undefined;
  home.value = undefined;
  project.value = undefined;
  todo.value = undefined;
  workspace.value = undefined;
  void load(true);
}

async function loadMore(): Promise<void> {
  if (next.value === undefined || loadingMore.value) {
    return;
  }
  loadingMore.value = true;
  announce.value = "";
  try {
    const page = await fetchBricks(next.value);
    if (page.ok) {
      bricks.value = [...bricks.value, ...page.value.items];
      bayBricks.value = bricks.value.length;
      bayBricksMore.value = page.value.next != null;
      next.value = page.value.next ?? undefined;
      announce.value = m.bricks.loaded(page.value.items.length);
    } else {
      phase.value = page.failure;
    }
  } catch {
    phase.value = "unavailable";
  } finally {
    loadingMore.value = false;
  }
  // The button is gone (last page, or the error panel): its focus with it,
  // unless the person already moved on.
  if (next.value === undefined || phase.value !== "ready") {
    await nextTick();
    if (document.activeElement === document.body) {
      await focusMain();
    }
  }
}

async function leave(): Promise<void> {
  try {
    await signOut();
  } finally {
    me.value = undefined;
    phase.value = "signedOut";
    await focusMain();
  }
}

/**
 * An old `#/…` link followed inside the page: rewritten, then read like any
 * move, unless the `popstate` a browser sends with it already did (read once,
 * announced once).
 */
function onHashChange(): void {
  rewriteLegacyHash();
  if (JSON.stringify(parseRoute(currentAddress())) !== JSON.stringify(route.value)) {
    onRoute();
  }
}

let stopLinks: (() => void) | undefined;
onMounted(() => {
  window.addEventListener("popstate", onRoute);
  window.addEventListener("hashchange", onHashChange);
  stopLinks = interceptLinks();
  void load();
});
onBeforeUnmount(() => {
  window.removeEventListener("popstate", onRoute);
  window.removeEventListener("hashchange", onHashChange);
  stopLinks?.();
});
</script>

<template>
  <a
    class="skip-link ctl"
    href="#main"
    @click.prevent="focusMain"
  >{{ m.skip }}</a>
  <header class="masthead">
    <p class="brand pixel">
      {{ m.brand }}
    </p>
    <nav :aria-label="m.nav">
      <a
        v-if="me?.dashboard"
        class="nav-cell"
        :class="{ current: onDashboard }"
        href="/"
        :aria-current="route.page === 'home' ? 'page' : route.page === 'workspace' ? 'true' : undefined"
      >{{ m.navHome }}</a>
      <a
        class="nav-cell"
        :class="{ current: onCatalogue }"
        :href="projectsHref()"
        :aria-current="onCatalogue ? (route.page === 'projects' ? 'page' : 'true') : undefined"
      >{{ m.navCatalogue }}</a>
      <a
        v-if="me?.selfService"
        class="nav-cell"
        :class="{ current: route.page === 'selfService' }"
        href="/self-service"
        :aria-current="route.page === 'selfService' ? (route.offer === undefined ? 'page' : 'true') : undefined"
      >{{ m.navSelfService }}</a>
    </nav>
    <CommandBar
      v-if="me"
      :load="commandEntries"
    />
    <div class="who">
      <template v-if="me">
        <a
          class="meta"
          href="/me"
          :aria-current="route.page === 'me' ? 'page' : undefined"
        ><span class="visually-hidden">{{ m.signedInAs }} </span>{{ me.email }}<span class="visually-hidden"> — {{ m.account.link }}</span></a>
        <button
          type="button"
          class="ctl"
          @click="leave"
        >
          {{ m.signOut }}
        </button>
      </template>
      <ThemeMenu />
    </div>
  </header>
  <DailyBand
    v-if="me && daily?.message"
    :message="daily.message"
    :by="daily.messageBy"
  />

  <div class="sheet">
    <!-- The bay is the catalogue's; self-service has nothing in it (RFC 0013 §18). -->
    <SheetBay
      v-if="me && route.page !== 'selfService'"
      :route="route"
      :dashboard="me.dashboard"
      :projects="bayProjects?.length"
      :bricks="bayBricks"
      :bricks-more="bayBricksMore"
      :workspaces="bayWorkspaces"
      :blocking="bayBlocking"
      :teams="bayTeams"
    />
    <main
      id="main"
      tabindex="-1"
    >
      <h1
        class="pixel title"
        :class="{ 'visually-hidden': phase === 'ready' && (route.page === 'project' || route.page === 'brick' || route.page === 'workspace') }"
      >
        {{ route.page === 'todo' ? m.todo.heading : pageTitle }}
      </h1>

      <p
        v-if="phase === 'loading'"
        role="status"
        class="meta"
      >
        {{ m.loading }}
      </p>

      <section
        v-else-if="phase === 'signedOut'"
        class="panel"
        :class="{ error: login === 'denied' || login === 'error' }"
        aria-labelledby="panel-title"
      >
        <h2 id="panel-title">
          {{ loginPanel.title }}
        </h2>
        <p>{{ loginPanel.body }}</p>
        <a
          class="action"
          :href="signInHref(route)"
        >{{ m.signIn }}</a>
      </section>

      <section
        v-else-if="failurePanel"
        class="panel error"
        role="alert"
        aria-labelledby="panel-title"
      >
        <h2 id="panel-title">
          {{ failurePanel.title }}
        </h2>
        <p>{{ failurePanel.body }}</p>
        <button
          type="button"
          class="ctl"
          @click="load(true)"
        >
          {{ m.retry }}
        </button>
      </section>

      <template v-else>
        <section
          v-if="freshness?.stale && route.page !== 'project' && route.page !== 'brick' && route.page !== 'selfService' && route.page !== 'me' && route.page !== 'workspaces' && !onDashboard"
          class="stale"
          role="status"
          aria-labelledby="stale-title"
        >
          <StateMatrix
            kind="stale"
            :word="m.stale.title"
            aria-hidden="true"
          />
          <h2
            id="stale-title"
            class="visually-hidden"
          >
            {{ m.stale.title }}
          </h2>
          <p>{{ updatedAt ? m.stale.body(formatDate(updatedAt)) : m.stale.never }}</p>
        </section>

        <WorkspaceCard
          v-if="route.page === 'workspace' && workspace"
          :detail="workspace"
        />
        <HomePage
          v-else-if="onDashboard && workspaces"
          :workspaces="workspaces"
          :rows="queue"
          :blocks-truncated="home?.truncated === true"
          :projects="homeProjects"
          :bricks="homeBricks"
          :platform-rows="platformQueue"
          :updated-at="updatedAt"
          :memes="daily?.memes ?? []"
        />
        <WorkspacesTable
          v-else-if="route.page === 'workspaces' && workspaces"
          :list="workspaces"
        />
        <BrickCard
          v-else-if="route.page === 'brick' && brick"
          :detail="brick"
          :projects="bayProjects"
          :bricks="knownBricks"
          :workspaces="workspaces"
        />
        <ProjectCard
          v-else-if="route.page === 'project' && project"
          :project="project"
          :projects="bayProjects"
          :bricks="knownBricks"
          :plugins="me?.plugins"
        />
        <TodoPage
          v-else-if="route.page === 'todo' && todo"
          :todo="todo"
        />
        <MePage
          v-else-if="route.page === 'me' && identity"
          :identity="identity"
        />
        <SelfServicePage
          v-else-if="route.page === 'selfService'"
          :offer-id="route.offer"
        />
        <GraphPage
          v-else-if="route.page === 'graph'"
          :projects="projects"
          :bricks="graphBricks ?? []"
          :truncated="truncated"
          :bricks-unread="graphBricks === undefined"
          :view="route.view"
          :by="route.by"
          :group="route.group"
          :workspaces="workspaces"
        />
        <EgoGraph
          v-else-if="route.page === 'egoGraph'"
          :projects="projects"
          :bricks="graphBricks ?? []"
          :truncated="truncated"
          :bricks-unread="graphBricks === undefined"
          :kind="route.kind"
          :namespace="route.namespace"
          :name="route.name"
          :depth="route.depth"
          :view="route.view"
          :workspaces="workspaces"
        />
        <DeploymentsPage
          v-else-if="route.page === 'deployments'"
          :projects="projects"
          :bricks="graphBricks ?? []"
          :bricks-unread="graphBricks === undefined"
          :bricks-truncated="deployBricksMore"
          :truncated="truncated"
        />
        <template v-else-if="route.page === 'projects'">
          <div
            v-if="projects.length === 0"
            class="panel"
          >
            <p>{{ m.projects.empty }}</p>
            <p>{{ m.projects.emptyHint }}</p>
          </div>
          <ProjectsTable
            v-else
            :projects="projects"
            :team="route.team"
          />
          <p
            v-if="truncated"
            class="meta"
          >
            {{ m.projects.truncated }}
          </p>
        </template>
        <template v-else>
          <p
            v-if="bricks.length === 0"
            class="panel"
          >
            {{ m.bricks.empty }}
          </p>
          <BricksTable
            v-else
            :bricks="bricks"
          />
        </template>

        <p
          v-if="next && onBricks"
          class="more"
        >
          <button
            type="button"
            class="ctl"
            :aria-disabled="loadingMore"
            @click="loadMore"
          >
            {{ m.bricks.more }}
          </button>
        </p>

        <p
          class="visually-hidden"
          role="status"
        >
          {{ announce }}
        </p>

        <footer
          v-if="route.page !== 'project' && route.page !== 'brick' && route.page !== 'selfService' && route.page !== 'me' && route.page !== 'workspaces' && !onDashboard"
          class="meta foot"
        >
          {{ updatedAt ? m.updatedAt(formatDate(updatedAt)) : m.neverUpdated }}
        </footer>
      </template>
    </main>
  </div>
</template>

<style scoped>
.masthead {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--s4);
  padding: var(--s3) var(--s5);
  border-bottom: 1px dashed var(--rule-soft);
}
.brand { font-size: var(--t-px-md); font-weight: 700; margin: 0; }
/* Not `nav`: a scoped rule reaches the root of a child, and the bay is one. */
.masthead nav { display: flex; flex-wrap: wrap; border: 1px solid var(--rule-strong); }
.nav-cell {
  padding: var(--s2) var(--s3);
  font-size: var(--t-meta);
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-dim);
  text-decoration: none;
}
.nav-cell.current { background: var(--ink); color: var(--ground); font-weight: 700; }
.who { margin-left: auto; flex: none; display: flex; align-items: center; gap: var(--s3); min-width: 0; }
.who .meta { overflow-wrap: anywhere; }
.sheet { display: flex; flex-wrap: wrap; align-items: flex-start; }
main { flex: 999 1 560px; min-width: 0; padding: var(--s5) var(--s5) var(--s6); }
main:focus { outline: none; }
.title { font-size: var(--t-px-md); font-weight: 700; line-height: 1; margin: 0 0 var(--s5); }
.stale {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s3);
  align-items: baseline;
  padding: var(--s3) 0;
  margin-bottom: var(--s5);
  border-top: 1px solid var(--copper);
  border-bottom: 1px solid var(--copper);
}
.stale p { margin: 0; max-width: 72ch; }
.more { margin: var(--s4) 0 0; }
.foot { margin-top: var(--s5); padding-top: var(--s3); border-top: 1px dashed var(--rule-soft); }
@media (max-width: 900px) {
  .masthead { padding: var(--s3) var(--s4); }
  main { padding: var(--s5) var(--s4); }
}
</style>
