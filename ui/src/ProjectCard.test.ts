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

test("no contact: no line in the facts, one sentence in the tab", () => {
  const w = card({ contact: null, operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], dashboardUrl: null, links: [] } });
  expect(w.get(".facts").text()).not.toContain("Contact");
  const sec = w.get("#sec-exploitation");
  expect(sec.text()).toContain("Aucun lien d'exploitation pour ce composant.");
  expect(sec.text()).toContain("La team weebo n'a pas déclaré de contact.");
});
