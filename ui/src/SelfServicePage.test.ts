// RFC 0010 §4.5 in the page (phase 1): the team chosen first, none
// preselected, « Demander » disabled with its reason before; each closed
// offer keeps its reason on its row; the empty lines; the form's field
// errors under their field, the raw message in English; the result with
// « Copier » announced, and the Forgejo link only once main is protected.
import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, test, vi } from "vitest";
import type { LinkView, PullRequestStart, Rendered, SelfServicePage } from "./client";
import type { RenderRefusal, Result } from "./api";
import { offers } from "./stub/data";
import { parseRoute, selfServiceHref } from "./route";

const api = vi.hoisted(() => ({
  fetchOffers: vi.fn<() => Promise<Result<SelfServicePage>>>(),
  renderSelfService: vi.fn<() => Promise<{ ok: true; value: Rendered } | { ok: false; error: RenderRefusal }>>(),
  startPullRequest: vi.fn<() => Promise<{ ok: true; value: PullRequestStart } | { ok: false; error: RenderRefusal }>>(),
  renderSelfServicePath: vi.fn<() => Promise<{ ok: true; value: Rendered; links: LinkView[] } | { ok: false; error: RenderRefusal }>>(),
  startPathPullRequest: vi.fn<() => Promise<{ ok: true; value: PullRequestStart } | { ok: false; error: RenderRefusal }>>(),
}));
vi.mock("./api", () => api);

const { default: Page } = await import("./components/SelfServicePage.vue");

beforeEach(() => {
  vi.resetAllMocks();
  api.fetchOffers.mockResolvedValue({ ok: true, value: offers });
});

test("routes", () => {
  expect(parseRoute("/self-service")).toEqual({ page: "selfService" });
  expect(parseRoute("/self-service/component")).toEqual({ page: "selfService", offer: "component" });
  expect(parseRoute("/self-service/<x>").page).toBe("notFound");
  expect(selfServiceHref("component")).toBe("/self-service/component");
});

test("§6.P.1: no team chosen, « Demander » disabled and says why", async () => {
  const w = mount(Page, { props: {} });
  await flushPromises();
  const radios = w.findAll('input[type="radio"][name="ss-team"]');
  expect(radios).toHaveLength(3);
  expect(radios.every((r) => !(r.element instanceof HTMLInputElement) || !r.element.checked)).toBe(true);
  expect(w.text()).toContain("Choisissez une team.");
  const ask = w.findAll(".rows button");
  expect(ask).toHaveLength(2);
  expect(ask[0]?.attributes("aria-disabled")).toBe("true");
  expect(ask[0]?.attributes("aria-label")).toBe("Demander : Déclarer un projet — choisissez une team");
  expect(w.text()).not.toContain("Ouvertes");
});

test("team chosen: open and closed, each closure with its reason, the protection banner", async () => {
  const w = mount(Page, { props: {} });
  await flushPromises();
  await w.get('input[value="weebo"]').setValue(true);
  expect(w.text()).toContain("Ouvertes");
  expect(w.text()).toContain("Fermée : l'AppProject team-weebo n'autorise pas ce type.");
  expect(w.text()).toContain("main de weebo/platform n'est pas protégée. Demandez à un propriétaire de l'organisation weebo de la protéger.");
  expect(w.get(".rows a").attributes("href")).toBe("/self-service/component");
  await w.get('input[value="portail"]').setValue(true);
  expect(w.text()).toContain("Fermée : l'opérateur de ce type n'est pas installé.");
  expect(w.text()).not.toContain("n'est pas protégée");
  await w.get('input[value="mobile"]').setValue(true);
  expect(w.text()).toContain("Aucune offre n'est ouverte pour mobile : l'AppProject team-mobile n'autorise encore aucun type demandable.");
});

test("one team: taken and shown; no team: ask for access", async () => {
  api.fetchOffers.mockResolvedValue({ ok: true, value: { ...offers, teams: ["weebo"] } });
  const w = mount(Page, { props: {} });
  await flushPromises();
  expect(w.find('input[name="ss-team"]').exists()).toBe(false);
  expect(w.get(".team-line").text()).toContain("weebo");
  api.fetchOffers.mockResolvedValue({ ok: true, value: { ...offers, teams: [], teamRepos: [] } });
  const none = mount(Page, { props: {} });
  await flushPromises();
  expect(none.text()).toContain("Vous n'êtes membre d'aucune team");
});

test("§6.P.4: a schema refusal goes under its field, focused, raw message in English", async () => {
  api.renderSelfService.mockResolvedValue({
    ok: false,
    error: { kind: "fields", fields: [{ field: "spec.locations[0].slug", at: null, message: "Dépôt doit s'écrire propriétaire/nom.", raw: '"pas-un-slug" does not match' }] },
  });
  const w = mount(Page, { props: { offerId: "component" }, attachTo: document.body });
  await flushPromises();
  await w.get('input[value="weebo"]').setValue(true);
  await w.get("#ss-field-0").setValue("weebo-image");
  await w.get("#ss-field-2").setValue("pas-un-slug");
  await w.get("form").trigger("submit");
  await flushPromises();
  const input = w.get("#ss-field-2");
  expect(input.attributes("aria-invalid")).toBe("true");
  expect(input.attributes("aria-describedby")).toContain("ss-field-2-error");
  expect(w.get("#ss-field-2-error").text()).toContain("Dépôt doit s'écrire propriétaire/nom.");
  expect(w.get("#ss-field-2-error [lang=en]").text()).toContain("does not match");
  expect(document.activeElement).toBe(input.element);
  w.unmount();
});

test("no team, no request; a refusal is an alert", async () => {
  const w = mount(Page, { props: { offerId: "component" } });
  await flushPromises();
  await w.get("form").trigger("submit");
  await flushPromises();
  expect(api.renderSelfService).not.toHaveBeenCalled();
  expect(w.get('[role="alert"]').text()).toBe("Choisissez la team où créer l'objet.");
  await w.get('input[value="weebo"]').setValue(true);
  api.renderSelfService.mockResolvedValue({ ok: false, error: { kind: "code", code: "too_many_requests" } });
  await w.get("form").trigger("submit");
  await flushPromises();
  expect(w.get('[role="alert"]').text()).toBe("Trop de demandes : réessayez dans une minute.");
});

function rendered(newFileUrl: string | null): Rendered {
  return {
    offer: "component",
    team: "portail",
    yaml: "apiVersion: catalog.weebo.io/v1alpha1\nkind: Component\n<script>alert(1)</script>\n",
    file: "selfservice-component-weebo-image.yaml",
    teamRepo: "portail/platform",
    newFileUrl,
    notChecked: ["cel"],
  };
}

test("phase 1 result: the YAML as text, « Copier » announced, the link once protected", async () => {
  const writeText = vi.fn<(t: string) => Promise<void>>().mockResolvedValue();
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
  api.renderSelfService.mockResolvedValue({ ok: true, value: rendered("https://git.weebo.poc/portail/platform/_new/main/?filename=selfservice-component-weebo-image.yaml") });
  const w = mount(Page, { props: { offerId: "component" }, attachTo: document.body });
  await flushPromises();
  await w.get('input[value="portail"]').setValue(true);
  await w.get("form").trigger("submit");
  await flushPromises();
  expect(document.activeElement?.id).toBe("ss-result-title");
  expect(w.get("pre").text()).toContain("<script>alert(1)</script>");
  expect(w.find("pre script").exists()).toBe(false);
  expect(w.text()).toContain("Les règles CEL du CRD seront vérifiées par le cluster");
  const link = w.get('a[target="_blank"]');
  expect(link.attributes("rel")).toBe("noopener noreferrer");
  expect(link.attributes("href")).toContain("/portail/platform/_new/main/?filename=");
  expect(link.find("svg").exists()).toBe(true);
  expect(w.text()).toContain("« Créer une nouvelle branche pour ce commit et commencer une pull request »");
  await w.get(".gestures button").trigger("click");
  await flushPromises();
  expect(writeText).toHaveBeenCalledWith(rendered(null).yaml);
  expect(w.get('.result [role="status"]').text()).toBe("YAML copié");
  w.unmount();
});

test("decision 14: main not protected, no link, the instruction instead", async () => {
  api.renderSelfService.mockResolvedValue({ ok: true, value: rendered(null) });
  const w = mount(Page, { props: { offerId: "component" } });
  await flushPromises();
  await w.get('input[value="portail"]').setValue(true);
  await w.get("form").trigger("submit");
  await flushPromises();
  expect(w.find('a[target="_blank"]').exists()).toBe(false);
  expect(w.text()).toContain("main de portail/platform n'est pas encore protégée : pas de lien vers Forgejo.");
});

// RFC 0010 §4.5, phase 2: the button announced before the click, disabled
// while in flight, Forgejo's URL followed; the way back restores the form,
// focuses the outcome, refusals in role="alert" with « Copier ».
const FLOW = "weebo-selfservice-flow";
const start: PullRequestStart = {
  authorizeUrl: "https://git.weebo.poc/login/oauth/authorize?state=abc",
  file: "selfservice-component-weebo-image.yaml",
  teamRepo: "portail/platform",
  title: "Self-service : Component weebo-image (team portail)",
};
const linked = "https://git.weebo.poc/portail/platform/_new/main/?filename=selfservice-component-weebo-image.yaml";

async function verified(attach = false): Promise<ReturnType<typeof mount>> {
  api.renderSelfService.mockResolvedValue({ ok: true, value: rendered(linked) });
  const w = mount(Page, { props: { offerId: "component" }, ...(attach ? { attachTo: document.body } : {}) });
  await flushPromises();
  await w.get('input[value="portail"]').setValue(true);
  await w.get("#ss-field-0").setValue("weebo-image");
  await w.get("form").trigger("submit");
  await flushPromises();
  return w;
}

test("phase 2: announced before the click, one request while in flight, Forgejo's URL followed, the form kept", async () => {
  sessionStorage.clear();
  const assign = vi.spyOn(window.location, "assign").mockImplementation(() => undefined);
  let release: (v: { ok: true; value: PullRequestStart }) => void = () => undefined;
  api.startPullRequest.mockReturnValue(new Promise((r) => (release = r)));
  const w = await verified();
  expect(w.text()).toContain("Vous passerez par Forgejo pour autoriser le portail (sans écran après la première fois). Les comptes administrateurs de Forgejo sont refusés.");
  const button = w.get(".pr-line button");
  expect(button.attributes("aria-describedby")).toBe("ss-pr-why");
  // Edited after the render: the pull request is the YAML on screen, not the edit.
  await w.get("#ss-field-0").setValue("edited-since");
  await button.trigger("click");
  await flushPromises();
  expect(button.attributes("aria-disabled")).toBe("true");
  await button.trigger("click");
  expect(api.startPullRequest).toHaveBeenCalledTimes(1);
  expect(api.startPullRequest).toHaveBeenCalledWith({ offer: "component", team: "portail", values: { "metadata.name": "weebo-image", "spec.locations[0].forge": "forgejo", "spec.locations[0].slug": "", "spec.visibility": "Team" } });
  release({ ok: true, value: start });
  await flushPromises();
  expect(assign).toHaveBeenCalledWith(start.authorizeUrl);
  const saved: unknown = JSON.parse(sessionStorage.getItem(FLOW) ?? "{}");
  expect(saved).toMatchObject({ offer: "component", team: "portail", values: { "metadata.name": "weebo-image" }, authorizeUrl: start.authorizeUrl });
  assign.mockRestore();
});

test("phase 2 disabled with its reason: no OAuth2 client, main not protected; a refusal is an alert", async () => {
  api.fetchOffers.mockResolvedValue({ ok: true, value: { ...offers, pullRequests: { ready: false } } });
  const w = await verified();
  expect(w.get(".pr-line button").attributes("aria-disabled")).toBe("true");
  expect(w.get("#ss-pr-why").text()).toContain("l'application OAuth2 du portail n'est pas installée");
  await w.get(".pr-line button").trigger("click");
  expect(api.startPullRequest).not.toHaveBeenCalled();

  api.fetchOffers.mockResolvedValue({ ok: true, value: offers });
  const v = await verified();
  api.startPullRequest.mockResolvedValue({ ok: false, error: { kind: "code", code: "too_large" } });
  await v.get(".pr-line button").trigger("click");
  await flushPromises();
  expect(v.get('.result [role="alert"]').text()).toContain("trop longue pour passer par Forgejo");
});

function comeBackTo(query: string, saved: object | undefined): void {
  sessionStorage.clear();
  if (saved !== undefined) {
    sessionStorage.setItem(FLOW, JSON.stringify(saved));
  }
  window.history.replaceState(null, "", `/${query}#/self-service/component`);
}

const savedFlow = { offer: "component", team: "portail", values: { "metadata.name": "weebo-image", "spec.locations[0].slug": "a/b" }, file: start.file, title: start.title, teamRepo: "portail/platform", authorizeUrl: start.authorizeUrl };

test("back with a pull request: the form restored, the outcome focused, the link on the forge, the address cleaned", async () => {
  comeBackTo("?selfservice=ok&pr=12", savedFlow);
  api.renderSelfService.mockResolvedValue({ ok: true, value: rendered(linked) });
  const w = mount(Page, { props: { offerId: "component" }, attachTo: document.body });
  await flushPromises();
  // The PR is there: the form restored, not rendered again.
  expect(api.renderSelfService).not.toHaveBeenCalled();
  expect(w.get<HTMLInputElement>("#ss-field-0").element.value).toBe("weebo-image");
  expect(w.get<HTMLInputElement>("#ss-field-2").element.value).toBe("a/b");
  expect(w.get<HTMLInputElement>('input[value="portail"]').element.checked).toBe(true);
  const title = w.get("#ss-back-title");
  expect(title.text()).toContain("Ouverte");
  expect(w.get(".back").text()).toContain("Pull request #12 « Self-service : Component weebo-image (team portail) » ouverte par max sur portail/platform · à faire relire par la team.");
  expect(document.activeElement).toBe(title.element);
  expect(w.get(".back a").attributes("href")).toBe("https://git.weebo.poc/portail/platform/pulls/12");
  expect(w.get(".back a").attributes("aria-label")).toBe("Voir la pull request dans Forgejo (#12, nouvel onglet)");
  expect(window.location.search).toBe("");
  expect(sessionStorage.getItem(FLOW)).toBeNull();
  w.unmount();
});

test("back refused: every outcome has its sentence; refusals are alerts with « Copier »; Forgejo down offers a retry of the same flow", async () => {
  const cases: [string, string][] = [
    ["admin", "votre compte Forgejo est administrateur"],
    ["login_mismatch", "n'est pas le vôtre (max)"],
    ["denied", "Autorisation annulée dans Forgejo. Rien n'a été écrit."],
    ["expired", "Délai dépassé (10 min) : recommencez ; votre saisie est conservée."],
    ["session", "Votre session a expiré pendant l'autorisation : reconnectez-vous."],
    ["forbidden", "vous ne pouvez pas écrire dans portail/platform (403). Demandez l'accès à un propriétaire de l'organisation portail."],
    ["forge_down", "Forgejo ne répond pas. Rien n'a été écrit ; réessayez, ou passez par la phase 1."],
    ["state_mismatch", "ne correspond pas à votre demande"],
    ["conflict", "existe déjà avec un autre contenu"],
    ["exists", "une partie de cette demande existe déjà sur main (parmi selfservice-component-weebo-image.yaml)"],
    ["invalid_client", "ne reconnaît plus l'application du portail"],
    ["not_member", "plus membre de portail"],
    ["offer_closed", "L'offre s'est fermée"],
    ["unprotected", "n'est plus protégée"],
    ["invalid", "n'est plus valide"],
    ["<script>", "La pull request n'a pas pu être ouverte."],
  ];
  api.renderSelfService.mockResolvedValue({ ok: true, value: rendered(linked) });
  for (const [outcome, text] of cases) {
    comeBackTo(`?selfservice=${encodeURIComponent(outcome)}`, savedFlow);
    const w = mount(Page, { props: { offerId: "component" } });
    await flushPromises();
    const alert = w.get('.back [role="alert"]');
    expect(alert.text()).toContain(text);
    if (outcome !== "session") {
      expect(w.findAll(".back button").some((b) => b.text() === "Copier le YAML")).toBe(true);
    }
    expect(sessionStorage.getItem(FLOW)).toBeNull();
    if (outcome === "session") {
      // RFC 0015 decision 2: signing in again comes back to the offer.
      expect(w.get('.back a[href="/auth/login?next=%2Fself-service%2Fcomponent"]').text()).toBe("Se reconnecter");
    }
    if (outcome === "forge_down") {
      const assign = vi.spyOn(window.location, "assign").mockImplementation(() => undefined);
      const again = w.findAll(".back button").find((b) => b.text() === "Réessayer");
      await again?.trigger("click");
      expect(assign).toHaveBeenCalledWith(start.authorizeUrl);
      // Kept again for the retry's own return.
      expect(sessionStorage.getItem(FLOW)).not.toBeNull();
      sessionStorage.clear();
      assign.mockRestore();
    }
    w.unmount();
  }
  comeBackTo("?selfservice=already", savedFlow);
  const w = mount(Page, { props: { offerId: "component" } });
  await flushPromises();
  expect(w.get(".back").text()).toContain("Déjà déclaré : selfservice-component-weebo-image.yaml existe sur main.");
  expect(w.find('.back [role="alert"]').exists()).toBe(false);
});

test("T15: back with no number, no link; nothing saved, nothing restored", async () => {
  comeBackTo("?selfservice=ok", undefined);
  const w = mount(Page, { props: { offerId: "component" } });
  await flushPromises();
  expect(api.renderSelfService).not.toHaveBeenCalled();
  expect(w.get(".back").text()).toContain("Forgejo a renvoyé un lien hors de la forge : il n'est pas affiché.");
  expect(w.find(".back a").exists()).toBe(false);
});

test("back past ten minutes, no offer in the address: the outcome is still shown and focused", async () => {
  sessionStorage.clear();
  window.history.replaceState(null, "", "/?selfservice=expired#/self-service");
  const w = mount(Page, { props: {}, attachTo: document.body });
  await flushPromises();
  expect(w.get('.back [role="alert"]').text()).toContain("demande inconnue");
  expect(w.get("#ss-back-title").text()).toContain("Interrompu");
  expect(document.activeElement?.id).toBe("ss-back-title");
  w.unmount();
});

test("RFC 0011: a boolean is a checkbox on its default, a bounded name is prefilled and says its two forms", async () => {
  const field = (path: string, label: string, type: string, over: object = {}) => ({
    path, label, type, required: false, values: [], default: null, min: null, max: null, names: [], sameAs: null, ...over,
  });
  const repository = {
    id: "forgejo-repository",
    title: "Créer un dépôt",
    group: "forgejo.weebo.io",
    kind: "ForgejoRepository",
    fields: [
      field("metadata.name", "Nom", "dns-label", { required: true }),
      field("spec.organizationRef.remoteName", "Organisation", "dns-label", { required: true, names: ["{team}", "{team}-*"] }),
      field("spec.private", "Privé", "bool", { default: "true" }),
      field("spec.fromTemplate.gitHooks", "Hooks", "bool"),
    ],
    teams: [{ team: "portail", open: true, reason: "Open" }],
  };
  api.fetchOffers.mockResolvedValue({ ok: true, value: { ...offers, teams: ["portail"], offers: [repository] } });
  api.renderSelfService.mockResolvedValue({ ok: false, error: { kind: "code", code: "unavailable" } });
  const w = mount(Page, { props: { offerId: "forgejo-repository" } });
  await flushPromises();
  const boxes = w.findAll('input[type="checkbox"]');
  expect(boxes.map((b) => (b.element instanceof HTMLInputElement ? b.element.checked : undefined))).toEqual([true, false]);
  const org = w.findAll('input[type="text"]')[1];
  expect(org?.element instanceof HTMLInputElement ? org.element.value : undefined).toBe("portail");
  expect(w.text()).toContain("portail ou portail-… : minuscules, chiffres, « - »");
  await boxes[0]?.setValue(false);
  await w.get("form").trigger("submit");
  expect(api.renderSelfService.mock.calls[0]).toEqual([
    {
      offer: "forgejo-repository",
      team: "portail",
      values: { "metadata.name": "", "spec.organizationRef.remoteName": "portail", "spec.private": "false", "spec.fromTemplate.gitHooks": "false" },
    },
  ]);
});

// RFC 0012 §4.5: the paths first, each with its steps in words; a closed
// one names the step and its reason; the form says what it asks for; a
// step's error goes under the path's field with the offer's title; back
// from Forgejo, the links, https only.
const nameField = { path: "name", label: "Nom", type: "dns-label", required: true, values: [], default: null, min: null, max: null, names: [], sameAs: null };
const withPaths: SelfServicePage = {
  ...offers,
  paths: [
    {
      id: "nouveau-projet",
      title: "Nouveau projet",
      fields: [nameField],
      steps: ["forgejo-organization", "component"],
      teams: [
        { team: "mobile", open: false, reason: "NotInAppProject", step: "component" },
        { team: "portail", open: true, reason: "Open", step: null },
        { team: "weebo", open: false, reason: "UnknownOffer", step: "nope" },
      ],
    },
  ],
};

test("RFC 0012: a path lists its steps, and a closed one names the step that closes it", async () => {
  api.fetchOffers.mockResolvedValue({ ok: true, value: withPaths });
  const w = mount(Page, { props: {} });
  await flushPromises();
  await w.get('input[value="portail"]').setValue(true);
  expect(w.text()).toContain("Créer une organisation Forgejo, puis Déclarer un projet");
  expect(w.get(".rows a").attributes("href")).toBe("/self-service/nouveau-projet");
  await w.get('input[value="mobile"]').setValue(true);
  expect(w.text()).toContain("Fermé : Déclarer un projet — l'AppProject team-mobile n'autorise pas ce type.");
  await w.get('input[value="weebo"]').setValue(true);
  expect(w.text()).toContain("Fermé : nope — cette offre n'existe pas sur la plateforme.");
});

test("RFC 0012: a path's form asks its own routes, and a step's error sits under the path's field", async () => {
  api.fetchOffers.mockResolvedValue({ ok: true, value: withPaths });
  api.renderSelfServicePath.mockResolvedValue({
    ok: false,
    error: { kind: "fields", step: "component", fields: [{ field: "name", at: null, message: "Nom : trop long.", raw: null }] },
  });
  const w = mount(Page, { props: { offerId: "nouveau-projet" }, attachTo: document.body });
  await flushPromises();
  await w.get('input[value="portail"]').setValue(true);
  expect(w.findAll("ol.steps li").map((l) => l.text())).toEqual(["Créer une organisation Forgejo", "Déclarer un projet"]);
  await w.get("#ss-field-0").setValue("essai");
  await w.get("form").trigger("submit");
  await flushPromises();
  expect(api.renderSelfService).not.toHaveBeenCalled();
  expect(api.renderSelfServicePath.mock.calls[0]).toEqual([{ offer: "nouveau-projet", team: "portail", values: { name: "essai" } }]);
  expect(w.get("#ss-field-0-error").text()).toContain("Déclarer un projet : Nom : trop long.");
  expect(w.get("#ss-field-0").attributes("aria-describedby")).toContain("ss-field-0-error");

  const links = [{ label: "Ouvrir dans Che", url: "https://cde.dev.weebo.poc/#https://git.weebo.poc/portail/essai" }, { label: "Piège", url: "javascript:alert(1)" }];
  api.renderSelfServicePath.mockResolvedValue({ ok: true, value: { ...rendered(linked), offer: "nouveau-projet", file: "a.yaml, b.yaml" }, links });
  api.startPathPullRequest.mockResolvedValue({ ok: true, value: start });
  const assign = vi.spyOn(window.location, "assign").mockImplementation(() => undefined);
  await w.get("form").trigger("submit");
  await flushPromises();
  await w.findAll("button").find((b) => b.text() === "Ouvrir la pull request")?.trigger("click");
  await flushPromises();
  expect(api.startPullRequest).not.toHaveBeenCalled();
  expect(assign).toHaveBeenCalledWith(start.authorizeUrl);
  const saved: unknown = JSON.parse(sessionStorage.getItem(FLOW) ?? "null");
  assign.mockRestore();
  w.unmount();

  // Back from Forgejo: the links of the path, never a non-https one.
  window.history.replaceState(null, "", "/?selfservice=ok&pr=14#/self-service/nouveau-projet");
  const back = mount(Page, { props: { offerId: "nouveau-projet" } });
  await flushPromises();
  expect(back.get(".back").text()).toContain("Après la fusion :");
  const next = back.findAll(".next a");
  expect(next.map((a) => a.attributes("href"))).toEqual(["https://cde.dev.weebo.poc/#https://git.weebo.poc/portail/essai"]);
  expect(next[0]?.attributes("rel")).toBe("noopener noreferrer");
  expect(saved).toMatchObject({ offer: "nouveau-projet", links });
});
