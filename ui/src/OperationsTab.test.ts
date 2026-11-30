// RFC 0018 §4.5: each state of the Exploitation tab.
import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import type { ProjectOperations } from "./client";
import OperationsTab from "./components/OperationsTab.vue";

const ops: ProjectOperations = {
  dashboardUrl: "https://cs.weebo.poc/s?service=weebo-portail",
  links: [
    { title: "Supervision", url: "https://cs.weebo.poc/s?service=weebo-portail" },
    { title: "Tableau Grafana", url: "https://grafana.weebo.poc/d/app?var-app=weebo-portail" },
    { title: "Argo CD", url: "https://argo.weebo.poc/applications/argocd/weebo-portail" },
  ],
};

function tab(props: Partial<InstanceType<typeof OperationsTab>["$props"]> = {}) {
  return mount(OperationsTab, { props: { operations: ops, name: "weebo-portail", ...props } });
}

test("nominal: the links in the configuration's order, named by their text first", () => {
  const w = tab();
  expect(w.get("h3").text()).toBe("Exploitation");
  const links = w.findAll("a");
  expect(links.map((a) => a.text())).toEqual(["Supervision", "Tableau Grafana", "Argo CD"]);
  expect(links[1]?.attributes("aria-label")).toBe("Tableau Grafana : weebo-portail (nouvel onglet)");
  expect(links[1]?.attributes("target")).toBe("_blank");
  expect(links[1]?.attributes("rel")).toBe("noopener noreferrer");
  expect(w.text()).toContain("Liens construits par l'opérateur ; chaque outil s'ouvre avec vos droits.");
});

test("no link filled: said in words; a non-https link is never a link", () => {
  const w = tab({ operations: { dashboardUrl: null, links: [{ title: "x", url: "javascript:alert(1)" }] } });
  expect(w.find("a").exists()).toBe(false);
  expect(w.text()).toContain("Aucun lien d'exploitation pour ce composant.");
});

test("refused: the text of today", () => {
  const w = tab({ operations: null });
  expect(w.find("a").exists()).toBe(false);
  expect(w.text()).toContain("Réservé : cette dimension n'est lisible que par l'équipe propriétaire");
});

test("an operator of before RFC 0018: its one link, titled Supervision", () => {
  const w = tab({ operations: { dashboardUrl: "https://cs.weebo.poc/s", links: [] } });
  expect(w.get("a").text()).toBe("Supervision");
  expect(w.get("a").attributes("href")).toBe("https://cs.weebo.poc/s");
});

test("the contact comes last, with the team named; a link only when https", () => {
  const w = tab({ team: "weebo", contact: "https://chat.weebo.poc/channel/weebo-astreinte" });
  const last = w.findAll("p").at(-1);
  expect(last?.text()).toContain("Contact de la team weebo :");
  expect(last?.get("a").attributes("aria-label")).toBe("Contact de la team weebo : chat.weebo.poc/channel/weebo-astreinte (nouvel onglet)");
  const text = tab({ team: "weebo", contact: "#weebo-astreinte sur le chat" });
  expect(text.text()).toContain("Contact de la team weebo : #weebo-astreinte sur le chat");
  expect(text.findAll("a").length).toBe(3);
  expect(tab({ team: "weebo", contact: null }).text()).toContain("La team weebo n'a pas déclaré de contact.");
});

test("the runbook comes first, alone on its line", () => {
  const w = tab({ runbook: "https://wiki.weebo.poc/rb" });
  const first = w.findAll("a")[0];
  expect(first?.text()).toBe("Runbook");
  expect(first?.attributes("aria-label")).toBe("Runbook : weebo-portail (nouvel onglet)");
  expect(w.get("p.runbook").findAll("a").length).toBe(1);
});

test("production without a runbook: the sentence says the gesture and the file", () => {
  const w = tab({ runbook: null, runbookMissing: true });
  expect(w.get("p.runbook").text()).toBe("Aucun runbook déclaré. Ajoutez un lien titré « runbook » dans metadata.links de catalog-info.yaml.");
  // Any other project: nothing about a runbook.
  expect(tab({ runbook: null }).text()).not.toContain("runbook");
  // A non-https runbook is never a link.
  expect(tab({ runbook: "javascript:alert(1)" }).find("a[href^='javascript']").exists()).toBe(false);
});

test("a brick: no contact line at all", () => {
  expect(tab().text()).not.toContain("Contact");
});
