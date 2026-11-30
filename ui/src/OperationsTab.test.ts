// RFC 0018 §4.5: each state of the Exploitation tab.
import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import type { ProjectOperations } from "./client";
import OperationsTab from "./components/OperationsTab.vue";

const ops: ProjectOperations = {
  alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [],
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
  const w = tab({ operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], dashboardUrl: null, links: [{ title: "x", url: "javascript:alert(1)" }] } });
  expect(w.find("a").exists()).toBe(false);
  expect(w.text()).toContain("Aucun lien d'exploitation pour ce composant.");
});

test("refused: the text of today", () => {
  const w = tab({ operations: null });
  expect(w.find("a").exists()).toBe(false);
  expect(w.text()).toContain("Réservé : cette dimension n'est lisible que par l'équipe propriétaire");
});

test("an operator of before RFC 0018: its one link, titled Supervision", () => {
  const w = tab({ operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], dashboardUrl: "https://cs.weebo.poc/s", links: [] } });
  expect(w.get("a").text()).toBe("Supervision");
  expect(w.get("a").attributes("href")).toBe("https://cs.weebo.poc/s");
});

test("the contact comes last, with the team named; a link only when https", () => {
  const w = tab({ team: "weebo", contact: "https://chat.weebo.poc/channel/weebo-astreinte" });
  const last = w.findAll("p").at(-1);
  expect(last?.text()).toContain("Contact de la team weebo :");
  expect(last?.get("a").attributes("aria-label")).toBe("chat.weebo.poc/channel/weebo-astreinte : contact de la team weebo (nouvel onglet)");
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

// RFC 0019 §4.5: the alerts, above the runbook.
const AT = "2026-11-30T09:12:00Z";
const am = { id: "am", readAt: AT, fresh: true };
const critical = { source: "am", name: "HighErrorRate", severity: "critical" as const, since: AT, summary: null, link: "https://alertmanager.weebo.poc/#/a", stale: false };

test("alerts: severity in words, each link named by its alert and source, then the runbook", () => {
  const plain = { ...critical, source: "gatus", name: "api", severity: "warning" as const, link: null };
  const w = tab({ operations: { ...ops, alerts: [critical, plain], alertSources: [am, { ...am, id: "gatus" }] }, runbook: "https://wiki.weebo.poc/rb" });
  const block = w.get(".alerts");
  expect(block.text()).toContain("Alertes en cours · 2");
  const rows = block.findAll("li");
  expect(rows[0]?.text()).toContain("critique");
  expect(rows[0]?.get("a").attributes("aria-label")).toBe("Ouvrir HighErrorRate dans am (nouvel onglet)");
  expect(rows[1]?.text()).toContain("avertissement");
  expect(rows[1]?.text()).toContain("(gatus : pas de lien)");
  // Order: alerts, then the runbook, then the links.
  expect(w.html().indexOf("Alertes en cours")).toBeLessThan(w.html().indexOf("Runbook"));
});

test("no alert said only when every source was read lately", () => {
  expect(tab({ operations: { ...ops, alertSources: [am] } }).get(".alerts").text()).toContain("Aucune alerte en cours.");
  const late = tab({ operations: { ...ops, alertSources: [{ ...am, fresh: false }] } }).get(".alerts").text();
  expect(late).toContain("Alertes non lues : am.");
  expect(late).not.toContain("Aucune alerte");
});

test("a silent source: its stale lines and its condition, never « aucune alerte »", () => {
  const stale = { ...critical, severity: "unknown" as const, name: "DiskSlow", stale: true, link: null };
  const w = tab({
    operations: {
      ...ops,
      alerts: [stale],
      alertSources: [am],
      alertConditions: [{ source: "am", reason: "Unreachable", cause: "HTTP 503", since: AT }],
    },
  });
  const text = w.get(".alerts").text();
  expect(text).toContain("sévérité inconnue");
  expect(text).toContain("(pas à jour)");
  expect(text).toContain("Source am injoignable depuis le");
  const never = tab({ operations: { ...ops, alertConditions: [{ source: "am", reason: "Unreachable", cause: "timeout", since: AT }] } });
  expect(never.get(".alerts").text()).toContain("Alertes non lues : am.");
});

test("truncated, and alerts of this namespace attached to no component", () => {
  const w = tab({ operations: { ...ops, alerts: [critical], alertsTruncated: 4, alertsUnmatched: 3, alertSources: [am] } });
  const text = w.get(".alerts").text();
  expect(text).toContain("Alertes en cours · 1, et 4 autres alertes non affichées");
  expect(text).toContain("3 alertes de ce namespace ne sont rattachées à aucun composant.");
});

test("feature off: no alert line at all; a hostile name is text", () => {
  expect(tab().find(".alerts").exists()).toBe(false);
  const evil = { ...critical, name: "<img src=x onerror=alert(1)>", link: "javascript:alert(1)" };
  const w = tab({ operations: { ...ops, alerts: [evil], alertSources: [am] } });
  expect(w.find(".alerts img").exists()).toBe(false);
  expect(w.find("a[href^='javascript']").exists()).toBe(false);
  expect(w.get(".alerts").text()).toContain("<img src=x onerror=alert(1)>");
});
