// RFC 0018 §4.5 on the project's card: the contact under the facts, a link
// only when https (T2), and kept in the refused Exploitation tab.
import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import type { Project } from "./client";
import ProjectCard from "./components/ProjectCard.vue";

const CHAT = "https://chat.weebo.poc/channel/weebo-astreinte";

const project: Project = {
  namespace: "team-weebo",
  name: "weebo-portail",
  team: "weebo",
  contact: CHAT,
  ready: true,
  reason: "Ready",
  message: "confirmed",
  visibility: "team",
  sharedWith: [],
  warnings: [],
  title: "weebo-portail",
  tags: [],
  links: [],
  locations: [],
  deployments: [],
  checks: [],
  technologies: [],
  eolShown: false,
  interfaces: [],
  exposedHosts: [],
  operations: null,
};

function card(p: Partial<Project> = {}) {
  return mount(ProjectCard, { props: { project: { ...project, ...p } } });
}

test("the contact is a link under the facts, named by its text first", () => {
  const w = card();
  const facts = w.get(".facts");
  expect(facts.text()).toContain("Contact");
  const a = facts.get(`a[href='${CHAT}']`);
  expect(a.text()).toBe("chat.weebo.poc/channel/weebo-astreinte");
  expect(a.attributes("aria-label")).toBe("chat.weebo.poc/channel/weebo-astreinte : contact (nouvel onglet)");
});

test("T2: a contact that is not https is text, never a link", () => {
  const w = card({ contact: "javascript:alert(1)" });
  expect(w.find("a[href^='javascript']").exists()).toBe(false);
  expect(w.get(".facts").text()).toContain("javascript:alert(1)");
  const text = card({ contact: "#weebo-astreinte sur le chat" });
  expect(text.get(".facts").text()).toContain("#weebo-astreinte sur le chat");
});

test("refused Exploitation tab: the reserved text, and the contact still", () => {
  const sec = card().get("#sec-exploitation");
  expect(sec.text()).toContain("Réservé : cette dimension n'est lisible que par l'équipe propriétaire");
  expect(sec.text()).toContain("Contact de la team weebo :");
  expect(sec.find(`a[href='${CHAT}']`).exists()).toBe(true);
});

// RFC 0017 §4.5: the Déploiement section says the version, the state in
// words, the date, and the compare link only when behind.
const REV = "3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5";
const app = (over: Partial<Project["deployments"][number]>): Project["deployments"][number] => ({
  name: "forgejo",
  source: "argocd",
  sync: "Synced",
  health: "Healthy",
  link: null,
  revision: REV,
  deployedAt: "2026-12-02T12:10:04Z",
  via: "commit",
  state: "upToDate",
  stateReason: null,
  trackedRef: "develop",
  pinned: false,
  compareUrl: null,
  ...over,
});

test("the version, its date and the state in words", () => {
  const sec = card({ deployments: [app({})] }).get("#sec-deploiement");
  expect(sec.text()).toContain("3f2a9c1 (commit)");
  expect(sec.text()).toContain("déployée le 02/12 à");
  expect(sec.text()).toContain("à jour");
  expect(sec.find("a[href*='/compare/']").exists()).toBe(false);
});

test("behind: the ref it follows and a compare link opening in a new tab", () => {
  const url = `https://git.batleforc.fr/batleforc/weebo-si/compare/${REV}...develop`;
  const sec = card({ deployments: [app({ state: "behind", compareUrl: url })] }).get("#sec-deploiement");
  expect(sec.text()).toContain("en retard sur develop");
  const a = sec.get(`a[href='${url}']`);
  expect(a.text()).toContain("Comparer 3f2a9c1…develop sur la forge");
  expect(a.attributes("aria-label")).toMatch(/\(nouvel onglet\)$/);
  expect(a.attributes("rel")).toContain("noopener");
});

test("pinned, not comparable, unknown, and what the 32 left out", () => {
  const sec = card({
    deployments: [
      app({ name: "cache", state: "behind", trackedRef: "v2.1.0", pinned: true, compareUrl: "javascript:alert(1)" }),
      app({ name: "notify", state: "notComparable", stateReason: "noProjectSource", revision: null, via: null }),
      app({ name: "worker", state: "unknown" }),
    ],
    facetsOmitted: { total: 2, upToDate: 2 },
  }).get("#sec-deploiement");
  expect(sec.text()).toContain("épinglée sur v2.1.0 · en retard");
  expect(sec.find("a[href^='javascript']").exists()).toBe(false);
  expect(sec.text()).toContain("non comparable : aucune source de ce projet");
  expect(sec.text()).toContain("état inconnu");
  expect(sec.text()).toContain("et 2 autres Applications, toutes à jour.");
  const some = card({ deployments: [app({})], facetsOmitted: { total: 3, upToDate: 1 } }).get("#sec-deploiement");
  expect(some.text()).toContain("et 3 autres Applications.");
});

test("no contact: no line in the facts, one sentence in the tab", () => {
  const w = card({ contact: null, operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], dashboardUrl: null, links: [] } });
  expect(w.get(".facts").text()).not.toContain("Contact");
  const sec = w.get("#sec-exploitation");
  expect(sec.text()).toContain("Aucun lien d'exploitation pour ce composant.");
  expect(sec.text()).toContain("La team weebo n'a pas déclaré de contact.");
});
