<script setup lang="ts">
// Self-service (RFC 0010 §4.5, phase 1): the team chosen first, never for
// the viewer; the offers open and closed for it, each closure with its
// reason on its row (Rule beside its row); an offer's form, the object
// validated by the server, and the way into the team repository: the YAML
// to copy and, once main is protected, the Forgejo link. Phase 2: « Ouvrir
// la pull request » sends the person through Forgejo's authorization; the
// form is kept in sessionStorage, restored on the way back, and the outcome
// gets the focus (refusals in role="alert"), with « Copier » as a way out.
// RFC 0012: a path is filled like an offer (its fields are keyed by their
// id), says which offers it asks for, and ends on its links.
import { computed, nextTick, onMounted, ref, watch } from "vue";
import type { FieldProblem, FieldView, LinkView, OfferView, PathView, Rendered, SelfServicePage } from "../client";
import { fetchOffers, renderSelfService, renderSelfServicePath, startPathPullRequest, startPullRequest, type Failure } from "../api";
import { safeHref } from "../bricks";
import { messages } from "../messages";
import { selfServiceHref, signInHref } from "../route";
import DotIcon from "./DotIcon.vue";
import StateMatrix from "./StateMatrix.vue";

const props = defineProps<{ offerId?: string | undefined }>();
const s = messages.selfService;

const phase = ref<"loading" | "ready" | Failure>("loading");
const page = ref<SelfServicePage>();
const team = ref<string>();
const filter = ref("");
const values = ref<Record<string, string>>({});
const errors = ref<FieldProblem[]>([]);
const refusal = ref<string>();
const result = ref<Rendered>();
/** A path's links, as its last render gave them. */
const links = ref<LinkView[]>([]);
/** The request `result` answers: the pull request carries it, never a later edit. */
const sent = ref<{ offer: string; team: string; values: Record<string, string> }>();
const submitting = ref(false);
const copyStatus = ref("");
const resultTitle = ref<HTMLElement>();

/** What the tab keeps across Forgejo's authorization (RFC 0010 §4.2). */
type SavedFlow = { offer: string; team: string; values: Record<string, string>; file: string; title: string; teamRepo: string; authorizeUrl: string; links?: LinkView[] };
const FLOW_KEY = "weebo-selfservice-flow";
const OUTCOMES = new Set(["ok", "already", "exists", "admin", "login_mismatch", "denied", "expired", "session", "state_mismatch", "not_member", "offer_closed", "unprotected", "invalid", "forbidden", "conflict", "forge_down", "invalid_client", "error"]);
const opening = ref(false);
const prRefusal = ref<string>();
const back = ref<{ outcome: string; pr: number | undefined; flow: SavedFlow | undefined }>();
const backTitle = ref<HTMLElement>();

function isSaved(v: unknown): v is SavedFlow {
  if (typeof v !== "object" || v === null) {
    return false;
  }
  const strings = ["offer", "team", "file", "title", "teamRepo", "authorizeUrl"].every((k) => k in v && typeof Object.entries(v).find(([key]) => key === k)?.[1] === "string");
  const vals = "values" in v && typeof v.values === "object" && v.values !== null && Object.values(v.values).every((x) => typeof x === "string");
  const isLink = (l: unknown): boolean => typeof l === "object" && l !== null && "label" in l && typeof l.label === "string" && "url" in l && typeof l.url === "string";
  const linksOk = !("links" in v) || (Array.isArray(v.links) && v.links.every(isLink));
  return strings && vals && linksOk;
}

function readSaved(): SavedFlow | undefined {
  try {
    const raw = sessionStorage.getItem(FLOW_KEY);
    const v: unknown = raw === null ? undefined : JSON.parse(raw);
    return isSaved(v) ? v : undefined;
  } catch {
    return undefined;
  }
}

function forget(): void {
  try {
    sessionStorage.removeItem(FLOW_KEY);
  } catch {
    // Nothing kept: nothing to forget.
  }
}

/** `?selfservice=<outcome>[&pr=<n>]`, read once and taken off the address. */
function readReturn(): { outcome: string; pr: number | undefined } | undefined {
  const q = new URLSearchParams(window.location.search);
  const raw = q.get("selfservice");
  if (raw === null) {
    return undefined;
  }
  window.history.replaceState(null, "", window.location.pathname + window.location.hash);
  const n = Number(q.get("pr"));
  return { outcome: OUTCOMES.has(raw) ? raw : "error", pr: Number.isInteger(n) && n > 0 ? n : undefined };
}

/** Over six teams, the radio group gets a filter (RFC 0010 §4.2). */
const shownTeams = computed(() => {
  const all = page.value?.teams ?? [];
  const f = filter.value.trim().toLowerCase();
  return all.length > 6 && f !== "" ? all.filter((t) => t.includes(f)) : all;
});

/** The path asked for, unless an offer bears the same id (the server closes it). */
const path = computed<PathView | undefined>(() => (page.value?.offers.some((o) => o.id === props.offerId) === true ? undefined : page.value?.paths.find((p) => p.id === props.offerId)));
const offer = computed<Pick<OfferView, "id" | "title" | "fields"> | undefined>(() => page.value?.offers.find((o) => o.id === props.offerId) ?? path.value);

function rowOf(o: OfferView | PathView, t: string): { open: boolean; reason: string; step?: string | null } {
  return o.teams.find((r) => r.team === t) ?? { open: false, reason: "Unknown" };
}

/** An offer's title, for a path's steps. */
const titleOf = (id: string): string => page.value?.offers.find((o) => o.id === id)?.title ?? id;

function pathClosed(p: PathView, t: string): string {
  const row = rowOf(p, t);
  return row.step == null ? s.path.closed(why(row.reason, t)) : s.path.closedStep(titleOf(row.step), why(row.reason, t));
}

function why(reason: string, t: string): string {
  switch (reason) {
    case "NotInAppProject":
      return s.reason.NotInAppProject(t);
    case "CrdMissing":
      return s.reason.CrdMissing();
    case "DeniedByPolicy":
      return s.reason.DeniedByPolicy(t);
    case "InvalidOffer":
      return s.reason.InvalidOffer();
    case "UnknownOffer":
      return s.reason.UnknownOffer();
    case "InvalidPath":
      return s.reason.InvalidPath();
    default:
      return s.reason.Unknown();
  }
}

const openOffers = computed(() => (team.value === undefined || page.value === undefined ? [] : page.value.offers.filter((o) => rowOf(o, team.value ?? "").open)));
const closedOffers = computed(() => (team.value === undefined || page.value === undefined ? [] : page.value.offers.filter((o) => !rowOf(o, team.value ?? "").open)));

/** Why nothing is open: the first closed offer's reason (« the condition missing »). */
const noneWhy = computed(() => {
  const t = team.value ?? "";
  const first = closedOffers.value[0];
  if (first === undefined) {
    return "";
  }
  const r = rowOf(first, t).reason;
  return r === "NotInAppProject" && closedOffers.value.every((o) => rowOf(o, t).reason === r)
    ? `l'AppProject team-${t} n'autorise encore aucun type demandable`
    : why(r, t);
});

const repo = computed(() => page.value?.teamRepos.find((r) => r.team === team.value));
const owner = (r: string): string => r.split("/")[0] ?? r;

/** The fields a person fills: `same_as` ones are the server's. */
const fields = computed(() => (offer.value?.fields ?? []).filter((f) => f.sameAs == null));

function initial(f: FieldView): string {
  if (f.default != null) {
    return f.default;
  }
  if (f.type === "bool") {
    return "false";
  }
  if (team.value === undefined) {
    return "";
  }
  // The team's own name when it is allowed, else the prefix to complete.
  return f.names.includes("{team}") ? team.value : f.names.includes("{team}-*") ? `${team.value}-` : "";
}

function resetForm(): void {
  values.value = Object.fromEntries(fields.value.map((f) => [f.path, initial(f)]));
  errors.value = [];
  refusal.value = undefined;
  result.value = undefined;
  links.value = [];
  sent.value = undefined;
  copyStatus.value = "";
  prRefusal.value = undefined;
  back.value = undefined;
}

watch([offer, team], resetForm);

function hint(f: FieldView): string | undefined {
  if (f.names.length > 0 && team.value !== undefined) {
    return s.form.namesHint(team.value, f.names.includes("{team}"), f.names.includes("{team}-*"));
  }
  switch (f.type) {
    case "dns-label":
      return s.form.dnsHint;
    case "slug":
      return s.form.slugHint;
    case "int":
      return s.form.intHint(f.min, f.max);
    default:
      return undefined;
  }
}

const errorOf = (path: string): FieldProblem | undefined => errors.value.find((e) => e.field === path);
// An error with no shown field (a server path, a `same_as` one) goes to the bottom.
const bottomErrors = computed(() => errors.value.filter((e) => e.field == null || !fields.value.some((f) => f.path === e.field)));
const id = (i: number): string => `ss-field-${String(i)}`;

function describedBy(f: FieldView, i: number): string | undefined {
  const ids = [hint(f) === undefined ? undefined : `${id(i)}-hint`, errorOf(f.path) === undefined ? undefined : `${id(i)}-error`].filter((x) => x !== undefined);
  return ids.length > 0 ? ids.join(" ") : undefined;
}

async function load(): Promise<void> {
  phase.value = "loading";
  try {
    const r = await fetchOffers();
    if (!r.ok) {
      phase.value = r.failure;
      return;
    }
    page.value = r.value;
    // One team: taken and shown. Several: none chosen (decision 9).
    const only = r.value.teams.length === 1 ? r.value.teams[0] : undefined;
    if (only !== undefined) {
      team.value = only;
    }
    phase.value = "ready";
    resetForm();
    await comeBack(r.value);
  } catch {
    phase.value = "unavailable";
  }
}

/** Back from Forgejo: the form restored, rendered again (the YAML to copy, phase 1 below), the outcome focused. */
async function comeBack(p: SelfServicePage): Promise<void> {
  const ret = readReturn();
  if (ret === undefined) {
    return;
  }
  // Let the offer's first reset run before anything is restored.
  await nextTick();
  // Read once: the retry keeps it in memory, the browser no longer does.
  const flow = readSaved();
  forget();
  if (flow !== undefined && flow.offer === props.offerId && p.teams.includes(flow.team)) {
    team.value = flow.team;
    await nextTick();
    values.value = Object.fromEntries(fields.value.map((f) => [f.path, flow.values[f.path] ?? initial(f)]));
    // The YAML again, for « Copier » and phase 1; not once the PR is there,
    // nor signed out (the render would only add a second alert).
    if (!["ok", "already", "session"].includes(ret.outcome)) {
      await submit(false);
    }
  }
  back.value = { ...ret, flow };
  await nextTick();
  backTitle.value?.focus();
}

const prBlocked = computed(() => page.value?.pullRequests?.ready !== true || result.value?.newFileUrl == null);
const prWhy = computed(() => {
  if (page.value?.pullRequests?.ready !== true) {
    return s.pr.notReady;
  }
  return result.value?.newFileUrl == null ? s.pr.unprotected(result.value?.teamRepo ?? "") : s.pr.before;
});

async function openPr(): Promise<void> {
  const body = sent.value;
  if (opening.value || prBlocked.value || body === undefined) {
    return;
  }
  prRefusal.value = undefined;
  await nextTick();
  opening.value = true;
  try {
    const r = path.value === undefined ? await startPullRequest(body) : await startPathPullRequest(body);
    if (!r.ok) {
      prRefusal.value = r.error.kind === "code" ? prRefusalText(r.error.code, r.error.reason) : s.pr.invalid;
      opening.value = false;
      return;
    }
    const saved: SavedFlow = { ...body, file: r.value.file, title: r.value.title, teamRepo: r.value.teamRepo, authorizeUrl: r.value.authorizeUrl, links: links.value };
    try {
      sessionStorage.setItem(FLOW_KEY, JSON.stringify(saved));
    } catch {
      // No storage: the flow works, the form is only not restored.
    }
    // The button stays disabled: the page is leaving for Forgejo.
    window.location.assign(r.value.authorizeUrl);
  } catch {
    prRefusal.value = s.refused.unavailable;
    opening.value = false;
  }
}

function prRefusalText(code: string, reason: string | undefined): string {
  switch (code) {
    case "too_large":
      return s.pr.too_large;
    case "no_client":
      return s.pr.no_client;
    case "unprotected":
      return s.pr.unprotected(result.value?.teamRepo ?? "");
    default:
      return refusalText(code, reason);
  }
}

/** A retry of the same flow, within its ten minutes: a cut flow resumes. */
function retry(): void {
  const flow = back.value?.flow;
  if (flow !== undefined) {
    try {
      // Forgotten on the way back: the retry's own return needs it again.
      sessionStorage.setItem(FLOW_KEY, JSON.stringify(flow));
    } catch {
      // No storage: the flow works, the form is only not restored.
    }
    window.location.assign(flow.authorizeUrl);
  }
}

/** After the merge (RFC 0012 §4.5): the path's links, https only. */
const backLinks = computed(() =>
  (back.value?.flow?.links ?? []).flatMap((l) => {
    const href = safeHref(l.url);
    return href === undefined ? [] : [{ label: l.label, href }];
  }),
);

const backView = computed(() => {
  const b = back.value;
  if (b === undefined) {
    return undefined;
  }
  const t = b.flow?.team ?? team.value ?? "";
  const repoName = b.flow?.teamRepo ?? repo.value?.repo ?? "";
  const login = page.value?.login ?? "vous";
  const refused = (text: string): { ok: boolean; word: string; text: string; link: string | undefined } => ({ ok: false, word: s.pr.refusedWord, text, link: undefined });
  // Cancelled, timed out, an outage: not a policy refusal.
  const stopped = (text: string): { ok: boolean; word: string; text: string; link: string | undefined } => ({ ok: false, word: s.pr.stoppedWord, text, link: undefined });
  switch (b.outcome) {
    case "ok":
      return b.pr === undefined || repoName === ""
        ? { ok: true, word: s.pr.okWord, text: s.pr.okNoLink(login, repoName), link: undefined }
        : { ok: true, word: s.pr.okWord, text: s.pr.ok(b.pr, b.flow?.title ?? "", login, repoName), link: `${page.value?.forgeUrl ?? ""}/${repoName}/pulls/${String(b.pr)}` };
    case "already":
      return { ok: true, word: s.result.word, text: s.pr.already(b.flow?.file ?? result.value?.file ?? ""), link: undefined };
    case "admin":
      return refused(s.pr.admin);
    case "login_mismatch":
      return refused(s.pr.login_mismatch(login));
    case "denied":
      return stopped(s.pr.denied);
    case "expired":
      return stopped(b.flow === undefined ? s.pr.expiredLost : s.pr.expired);
    case "session":
      return stopped(s.pr.session);
    case "state_mismatch":
      return refused(s.pr.state_mismatch);
    case "forbidden":
      return refused(s.pr.forbidden(repoName, owner(repoName)));
    case "conflict":
      return refused(s.pr.conflict);
    case "exists":
      return refused(s.pr.exists(b.flow?.file ?? ""));
    case "forge_down":
      return stopped(s.pr.forge_down);
    case "not_member":
      return refused(s.pr.not_member(t));
    case "offer_closed":
      return refused(s.pr.offer_closed);
    case "unprotected":
      return refused(s.pr.unprotected_back(repoName));
    case "invalid":
      return refused(s.pr.invalid);
    case "invalid_client":
      return stopped(s.pr.invalid_client);
    default:
      return stopped(s.pr.error);
  }
});

async function submit(focus = true): Promise<void> {
  if (submitting.value || offer.value === undefined) {
    return;
  }
  errors.value = [];
  refusal.value = undefined;
  result.value = undefined;
  sent.value = undefined;
  // A refusal said again must change the DOM to be announced again.
  await nextTick();
  if (team.value === undefined) {
    refusal.value = s.refused.team_required;
    return;
  }
  submitting.value = true;
  try {
    const body = { offer: offer.value.id, team: team.value, values: { ...values.value } };
    const asked = path.value === undefined ? undefined : await renderSelfServicePath(body);
    const r = asked ?? (await renderSelfService(body));
    // Another team or offer chosen meanwhile: this answer is no longer the form's.
    if (props.offerId !== body.offer || team.value !== body.team) {
      return;
    }
    if (r.ok) {
      result.value = r.value;
      links.value = asked?.ok === true ? asked.links : [];
      sent.value = body;
      if (focus) {
        await nextTick();
        resultTitle.value?.focus();
      }
      return;
    }
    const e = r.error;
    if (e.kind === "fields") {
      // A path's step refused: its offer's title before the message.
      const step = e.step;
      errors.value = step === undefined ? e.fields : e.fields.map((f) => ({ ...f, message: s.path.stepError(titleOf(step), f.message) }));
      await nextTick();
      const first = fields.value.findIndex((f) => errorOf(f.path) !== undefined);
      document.getElementById(first >= 0 ? id(first) : "ss-errors")?.focus();
      return;
    }
    refusal.value = e.step === undefined || e.code !== "offer_closed" ? refusalText(e.code, e.reason) : s.path.closedStep(titleOf(e.step), why(e.reason ?? "Unknown", team.value));
  } catch {
    refusal.value = s.refused.unavailable;
  } finally {
    submitting.value = false;
  }
}

function refusalText(code: string, reason: string | undefined): string {
  const t = team.value ?? "";
  switch (code) {
    case "team_required":
      return s.refused.team_required;
    case "not_member":
      return s.refused.not_member(t);
    case "offer_closed":
      return s.refused.offer_closed(why(reason ?? "Unknown", t));
    case "no_forgejo_user":
      return s.refused.no_forgejo_user;
    case "too_many_requests":
      return s.refused.too_many_requests;
    case "origin":
      return s.refused.origin;
    case "not_found":
      return s.refused.not_found;
    case "notFound":
      return messages.notFound.body;
    case "signedOut":
      return s.refused.signedOut;
    case "unavailable":
      return s.refused.unavailable;
    default:
      return s.refused.internal;
  }
}

async function copy(): Promise<void> {
  if (result.value === undefined) {
    return;
  }
  copyStatus.value = "";
  try {
    await navigator.clipboard.writeText(result.value.yaml);
    copyStatus.value = s.result.copied;
  } catch {
    copyStatus.value = s.result.copyFailed;
  }
}

/** « Réessayer »: the button leaves with the error panel, the focus goes to the content. */
async function reload(): Promise<void> {
  await load();
  if (back.value === undefined && document.activeElement === document.body) {
    document.getElementById("main")?.focus();
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <p
    v-if="phase === 'loading'"
    role="status"
    class="meta"
  >
    {{ s.loading }}
  </p>
  <section
    v-else-if="phase !== 'ready'"
    class="panel error"
    role="alert"
  >
    <p>{{ refusalText(phase, undefined) }}</p>
    <button
      type="button"
      class="ctl"
      @click="reload"
    >
      {{ messages.retry }}
    </button>
  </section>
  <template v-else-if="page">
    <section
      v-if="back && backView"
      class="back"
      aria-labelledby="ss-back-title"
    >
      <div :role="backView.ok ? undefined : 'alert'">
        <h3
          id="ss-back-title"
          ref="backTitle"
          tabindex="-1"
          class="result-title"
        >
          <StateMatrix
            :kind="backView.ok ? 'ok' : 'attention'"
            :word="backView.word"
          />
        </h3>
        <p class="back-text">
          {{ backView.text }}
        </p>
      </div>
      <p class="gestures">
        <a
          v-if="backView.link && back.pr"
          class="ctl"
          :href="backView.link"
          target="_blank"
          rel="noopener noreferrer"
          :aria-label="s.pr.seeLabel(back.pr)"
        >{{ s.pr.see }}<DotIcon name="out" /></a>
        <button
          v-if="!backView.ok && result"
          type="button"
          class="ctl"
          @click="copy"
        >
          {{ s.result.copy }}
        </button>
        <button
          v-if="back.outcome === 'forge_down' && back.flow"
          type="button"
          class="ctl"
          @click="retry"
        >
          {{ s.pr.retry }}
        </button>
        <a
          v-if="back.outcome === 'session'"
          class="ctl"
          :href="signInHref({ page: 'selfService', offer: props.offerId })"
        >{{ s.pr.signIn }}</a>
      </p>
      <template v-if="backView.ok && backLinks.length > 0">
        <p class="note">
          {{ s.path.after }}
        </p>
        <ul class="next">
          <li
            v-for="l in backLinks"
            :key="l.href"
          >
            <a
              :href="l.href"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="s.path.linkLabel(l.label)"
            >{{ l.label }}<DotIcon name="out" /></a>
          </li>
        </ul>
      </template>
    </section>
    <p
      v-if="page.offers.length === 0"
      class="panel"
    >
      {{ s.noOffer }}
    </p>
    <p
      v-else-if="page.teams.length === 0"
      class="panel"
    >
      {{ s.noTeam }}
    </p>
    <template v-else>
      <section
        v-if="page.stale"
        class="banner stale-line"
        role="status"
      >
        <StateMatrix
          kind="stale"
          :word="messages.checks.value.unknown"
        />
        <p>{{ s.stale }}</p>
      </section>

      <p
        v-if="page.teams.length === 1"
        class="team-line"
      >
        <span class="meta">{{ s.team }}</span> <strong>{{ team }}</strong>
      </p>
      <fieldset
        v-else
        class="teams"
        aria-describedby="ss-team-hint"
      >
        <legend class="meta">
          {{ s.team }}
        </legend>
        <label
          v-if="page.teams.length > 6"
          class="filter"
        >
          <span class="meta">{{ s.filter }}</span>
          <input
            v-model="filter"
            type="search"
            autocomplete="off"
          >
        </label>
        <label
          v-for="t in shownTeams"
          :key="t"
          class="radio"
        >
          <input
            v-model="team"
            type="radio"
            name="ss-team"
            :value="t"
          >
          {{ t }}
        </label>
        <span
          v-if="page.teams.length > 6 && shownTeams.length === 0"
          class="hint"
          role="status"
        >{{ s.noMatch }}</span>
        <span
          v-if="team === undefined"
          id="ss-team-hint"
          class="hint"
        >{{ s.chooseTeam }}</span>
      </fieldset>
      <p
        v-if="page.truncated"
        class="meta"
      >
        {{ s.truncated }}
      </p>

      <section
        v-if="team !== undefined && repo && repo.protected !== true"
        class="banner"
        :aria-label="s.protection.landmark"
      >
        <StateMatrix
          :kind="repo.protected === false ? 'attention' : 'stale'"
          :word="repo.protected === false ? s.protection.word : messages.checks.value.unknown"
        />
        <p>
          {{ repo.protected === false ? s.protection.unprotected(repo.repo, owner(repo.repo)) : s.protection.unknown(repo.repo) }}
          <span
            class="meta"
            lang="en"
          >(branch-protection)</span>
        </p>
      </section>

      <!-- An offer's form, then its result. -->
      <section
        v-if="offer"
        class="form-zone"
        aria-labelledby="ss-form-title"
      >
        <p><a :href="selfServiceHref()">{{ s.form.back }}</a></p>
        <h2
          id="ss-form-title"
          class="pixel group"
        >
          {{ team === undefined ? offer.title : s.form.heading(offer.title, team) }}
        </h2>
        <template v-if="path">
          <p class="note">
            {{ s.path.asks }}
          </p>
          <ol class="steps">
            <li
              v-for="step in path.steps"
              :key="step"
            >
              {{ titleOf(step) }}
            </li>
          </ol>
        </template>
        <form
          novalidate
          @submit.prevent="submit()"
        >
          <template
            v-for="(f, i) in fields"
            :key="f.path"
          >
            <fieldset
              v-if="f.type === 'enum' && f.values.length <= 4"
              class="field"
              :aria-describedby="describedBy(f, i)"
            >
              <legend>
                {{ f.label }}<span
                  v-if="f.required"
                  class="meta"
                > · {{ s.form.required }}</span>
              </legend>
              <label
                v-for="(v, j) in f.values"
                :key="v"
                class="radio"
              >
                <input
                  :id="j === 0 ? id(i) : undefined"
                  v-model="values[f.path]"
                  type="radio"
                  :aria-invalid="errorOf(f.path) ? 'true' : undefined"
                  :name="id(i)"
                  :value="v"
                >
                {{ v }}
              </label>
              <span
                v-if="errorOf(f.path)"
                :id="`${id(i)}-error`"
                class="error"
              >{{ errorOf(f.path)?.message }} <span
                v-if="errorOf(f.path)?.raw"
                lang="en"
                class="raw"
              >({{ errorOf(f.path)?.raw }})</span></span>
            </fieldset>
            <div
              v-else-if="f.type === 'bool'"
              class="field"
            >
              <label class="radio">
                <input
                  :id="id(i)"
                  v-model="values[f.path]"
                  type="checkbox"
                  true-value="true"
                  false-value="false"
                  :aria-invalid="errorOf(f.path) ? 'true' : undefined"
                  :aria-describedby="describedBy(f, i)"
                >
                {{ f.label }}
              </label>
              <span
                v-if="errorOf(f.path)"
                :id="`${id(i)}-error`"
                class="error"
              >{{ errorOf(f.path)?.message }}</span>
            </div>
            <div
              v-else
              class="field"
            >
              <label :for="id(i)">{{ f.label }}<span
                v-if="f.required"
                class="meta"
              > · {{ s.form.required }}</span></label>
              <select
                v-if="f.type === 'enum'"
                :id="id(i)"
                v-model="values[f.path]"
                :aria-invalid="errorOf(f.path) ? 'true' : undefined"
                :aria-describedby="describedBy(f, i)"
              >
                <option
                  v-for="v in f.values"
                  :key="v"
                  :value="v"
                >
                  {{ v }}
                </option>
              </select>
              <input
                v-else
                :id="id(i)"
                v-model="values[f.path]"
                type="text"
                :inputmode="f.type === 'int' ? 'numeric' : undefined"
                :required="f.required"
                :aria-required="f.required ? 'true' : undefined"
                :aria-invalid="errorOf(f.path) ? 'true' : undefined"
                :aria-describedby="describedBy(f, i)"
                autocomplete="off"
                spellcheck="false"
                maxlength="256"
              >
              <span
                v-if="hint(f)"
                :id="`${id(i)}-hint`"
                class="hint"
              >{{ hint(f) }}</span>
              <span
                v-if="errorOf(f.path)"
                :id="`${id(i)}-error`"
                class="error"
              >{{ errorOf(f.path)?.message }} <span
                v-if="errorOf(f.path)?.raw"
                lang="en"
                class="raw"
              >({{ errorOf(f.path)?.raw }})</span></span>
            </div>
          </template>
          <div
            v-if="bottomErrors.length > 0"
            id="ss-errors"
            class="errors"
            tabindex="-1"
          >
            <p class="error">
              {{ s.form.errorsTitle }}
            </p>
            <ul>
              <li
                v-for="(e, k) in bottomErrors"
                :key="k"
              >
                {{ e.message }} <span
                  v-if="e.at"
                  class="meta"
                >{{ s.form.at(e.at) }}</span> <span
                  v-if="e.raw"
                  lang="en"
                  class="raw"
                >({{ e.raw }})</span>
              </li>
            </ul>
          </div>
          <p
            v-if="refusal"
            class="error"
            role="alert"
          >
            {{ refusal }}
          </p>
          <p
            v-if="team === undefined"
            id="ss-submit-why"
            class="hint"
          >
            {{ s.form.chooseTeamFirst }}
          </p>
          <button
            type="submit"
            class="action"
            :aria-describedby="team === undefined ? 'ss-submit-why' : undefined"
            :aria-disabled="submitting || team === undefined ? 'true' : undefined"
          >
            {{ submitting ? s.form.submitting : s.form.submit }}
          </button>
        </form>

        <section
          v-if="result"
          class="result"
          aria-labelledby="ss-result-title"
        >
          <h3
            id="ss-result-title"
            ref="resultTitle"
            tabindex="-1"
            class="result-title"
          >
            <StateMatrix
              kind="ok"
              :word="s.result.word"
            />
            {{ s.result.title(result.team, result.file) }}
          </h3>
          <p
            v-if="result.notChecked.includes('cel')"
            class="note"
          >
            {{ s.result.cel }}
          </p>
          <p
            v-if="result.notChecked.includes('format')"
            class="note"
          >
            {{ s.result.format }}
          </p>
          <template v-if="page.pullRequests">
            <p class="pr-line">
              <button
                type="button"
                class="action"
                aria-describedby="ss-pr-why"
                :aria-disabled="prBlocked || opening ? 'true' : undefined"
                @click="openPr"
              >
                {{ opening ? s.pr.opening : s.pr.open }}
              </button>
            </p>
            <p
              id="ss-pr-why"
              class="note"
            >
              {{ prWhy }}
            </p>
            <p
              v-if="prRefusal"
              class="error"
              role="alert"
            >
              {{ prRefusal }}
            </p>
          </template>
          <pre
            class="yaml"
            role="region"
            tabindex="0"
            :aria-label="s.result.yaml"
          ><code>{{ result.yaml }}</code></pre>
          <p class="gestures">
            <button
              type="button"
              class="ctl"
              @click="copy"
            >
              {{ s.result.copy }}
            </button>
            <a
              v-if="result.newFileUrl"
              class="ctl"
              :href="result.newFileUrl"
              target="_blank"
              rel="noopener noreferrer"
              :aria-label="s.result.forgejoLabel(result.teamRepo)"
            >{{ s.result.forgejo }}<DotIcon name="out" /></a>
          </p>
          <p
            class="visually-hidden"
            role="status"
          >
            {{ copyStatus }}
          </p>
          <p v-if="result.newFileUrl">
            {{ s.result.paste }}
          </p>
          <p v-else>
            {{ s.result.noLink(result.teamRepo, owner(result.teamRepo), result.file) }}
          </p>
          <p class="note">
            {{ s.result.after }}
          </p>
        </section>
      </section>

      <!-- The offers: before the choice, without the open/closed split. -->
      <template v-else-if="team === undefined">
        <h2 class="pixel group">
          {{ s.offers }}
        </h2>
        <ul class="rows">
          <li
            v-for="o in page.offers"
            :key="o.id"
          >
            <span class="name">{{ o.title }}</span>
            <span class="detail">{{ o.group }}/{{ o.kind }}</span>
            <span class="act"><button
              type="button"
              class="ctl"
              aria-disabled="true"
              :aria-label="s.askDisabled(o.title)"
            >{{ s.ask }}</button></span>
          </li>
        </ul>
      </template>
      <template v-else>
        <template v-if="page.paths.length > 0">
          <h2 class="pixel group">
            {{ s.path.title }} <span class="count">{{ page.paths.length }}</span>
          </h2>
          <ul class="rows">
            <li
              v-for="p in page.paths"
              :key="p.id"
            >
              <StateMatrix
                :kind="rowOf(p, team).open ? 'ok' : 'attention'"
                :word="rowOf(p, team).open ? s.openWord : s.closedWord"
              />
              <span class="what">
                <span class="name">{{ p.title }}</span>
                <span class="detail">{{ p.steps.map(titleOf).join(s.path.then) }}</span>
                <span
                  v-if="!rowOf(p, team).open"
                  class="text"
                >{{ pathClosed(p, team) }}</span>
              </span>
              <span class="act"><a
                v-if="rowOf(p, team).open"
                class="ctl"
                :href="selfServiceHref(p.id)"
                :aria-label="s.askNamed(p.title)"
              >{{ s.ask }}<DotIcon name="next" /></a></span>
            </li>
          </ul>
        </template>
        <p
          v-if="openOffers.length === 0"
          class="none"
        >
          {{ s.none(team, noneWhy) }}
        </p>
        <template v-else>
          <h2 class="pixel group">
            {{ s.open }} <span class="count">{{ openOffers.length }}</span>
          </h2>
          <ul class="rows">
            <li
              v-for="o in openOffers"
              :key="o.id"
            >
              <StateMatrix
                kind="ok"
                :word="s.openWord"
              />
              <span class="what">
                <span class="name">{{ o.title }}</span>
                <span class="detail">{{ o.group }}/{{ o.kind }}</span>
              </span>
              <span class="act"><a
                class="ctl"
                :href="selfServiceHref(o.id)"
                :aria-label="s.askNamed(o.title)"
              >{{ s.ask }}<DotIcon name="next" /></a></span>
            </li>
          </ul>
        </template>
        <template v-if="closedOffers.length > 0">
          <h2 class="pixel group">
            {{ s.closed }} <span class="count">{{ closedOffers.length }}</span>
          </h2>
          <ul class="rows">
            <li
              v-for="o in closedOffers"
              :key="o.id"
            >
              <StateMatrix
                kind="attention"
                :word="s.closedWord"
              />
              <span class="what">
                <span class="name">{{ o.title }}</span>
                <span class="detail">{{ o.group }}/{{ o.kind }}</span>
                <span class="text">{{ s.closedBecause(why(rowOf(o, team).reason, team)) }}</span>
              </span>
              <span />
            </li>
          </ul>
        </template>
      </template>
    </template>
  </template>
</template>

<style scoped>
.team-line { margin: 0 0 var(--s4); font-size: var(--t-row); }
.teams { display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--s2) var(--s4); border: 0; padding: 0; margin: 0 0 var(--s4); }
.teams legend { float: left; margin-right: var(--s4); padding: 0; }
.radio { display: inline-flex; align-items: center; gap: var(--s2); font-size: var(--t-row); }
.filter { display: flex; flex-basis: 100%; gap: var(--s3); align-items: baseline; }
.hint { font-size: var(--t-meta); color: var(--ink-dim); }
.banner { display: flex; flex-wrap: wrap; gap: var(--s3); align-items: baseline; padding: var(--s3) 0; margin-bottom: var(--s4); border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule-strong); }
.banner p { margin: 0; max-width: 80ch; }
.stale-line { border-color: var(--copper); }
.group { display: flex; justify-content: space-between; align-items: baseline; margin: var(--s5) 0 0; padding-bottom: var(--s2); border-bottom: 1px solid var(--rule-strong); font-size: var(--t-px-sm); font-weight: 400; }
.count { font-family: var(--face-text); font-size: var(--t-row); color: var(--ink-dim); }
.none { margin: var(--s4) 0 0; padding: var(--s3) 0; color: var(--ink-dim); border-bottom: 1px dashed var(--rule-soft); }
.rows { list-style: none; margin: 0; padding: 0; }
.rows li { display: grid; grid-template-columns: 9.5rem minmax(0, 1fr) auto; gap: var(--s4); align-items: baseline; padding: var(--s3) 0; border-bottom: 1px dashed var(--rule-soft); }
.what { display: flex; flex-wrap: wrap; column-gap: var(--s3); row-gap: var(--s1); align-items: baseline; min-width: 0; }
.name, .text { font-size: var(--t-row); overflow-wrap: anywhere; }
.detail { font-size: var(--t-meta); color: var(--ink-dim); overflow-wrap: anywhere; }
.text { flex-basis: 100%; }
.act { display: flex; justify-content: flex-end; }
.act .ctl { text-decoration: none; white-space: nowrap; }
.form-zone form { display: grid; gap: var(--s4); max-width: 64ch; margin-top: var(--s4); }
.field { display: grid; gap: var(--s1); border: 0; padding: 0; margin: 0; }
.field legend { padding: 0; margin-bottom: var(--s1); }
fieldset.field { display: flex; flex-wrap: wrap; gap: var(--s2) var(--s4); }
fieldset.field .error { flex-basis: 100%; }
input[type="text"], input[type="search"], select {
  background: var(--ground);
  color: var(--ink);
  font-family: var(--face-text);
  font-size: var(--t-row);
  padding: var(--s2) var(--s3);
  border: 1px solid var(--rule-strong);
  border-radius: var(--radius);
  caret-color: var(--accent);
  max-width: 100%;
}
input[aria-invalid="true"], select[aria-invalid="true"] { border-color: var(--accent); }
.error { color: var(--accent); margin: 0; overflow-wrap: anywhere; }
.raw { color: var(--ink-dim); font-size: var(--t-meta); }
.errors ul { margin: var(--s2) 0 0; padding-left: var(--s4); }
.form-zone .action { justify-self: start; }
.action[aria-disabled="true"] { opacity: 0.5; cursor: default; }
.back { margin: var(--s4) 0; padding: var(--s3) 0; border-top: 1px solid var(--rule-strong); border-bottom: 1px solid var(--rule-strong); max-width: 80ch; }
.back .result-title { margin: 0; }
.back-text { margin: var(--s2) 0; }
.back [role="alert"] .back-text { color: var(--accent); }
.steps, .next { margin: var(--s2) 0 0; padding-left: var(--s5); font-size: var(--t-row); }
.pr-line { margin: var(--s3) 0 0; }
.result { margin-top: var(--s5); padding-top: var(--s4); border-top: 1px solid var(--rule-strong); max-width: 80ch; }
.result-title { display: flex; flex-wrap: wrap; gap: var(--s3); align-items: baseline; font-size: var(--t-row); font-weight: 400; margin: 0 0 var(--s3); overflow-wrap: anywhere; }
.note { color: var(--ink-dim); }
.yaml { margin: var(--s3) 0; padding: var(--s3); border: 1px solid var(--rule-strong); background: var(--ground-sunk); overflow-x: auto; font-size: var(--t-body); }
.gestures { display: flex; flex-wrap: wrap; gap: var(--s3); }
.gestures .ctl { text-decoration: none; }
@media (max-width: 720px) {
  .rows li { grid-template-columns: minmax(0, 1fr); gap: var(--s2); }
  .act { justify-content: flex-start; }
}
</style>
