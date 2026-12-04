// RFC 0018 §4.5: each state of the Exploitation tab.
import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import type { ProjectOperations } from "./client";
import OperationsTab from "./components/OperationsTab.vue";

const ops: ProjectOperations = {
  alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], changes: [], changeConditions: [],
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
  const w = tab({ operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], changes: [], changeConditions: [], dashboardUrl: null, links: [{ title: "x", url: "javascript:alert(1)" }] } });
  expect(w.find("a").exists()).toBe(false);
  expect(w.text()).toContain("Aucun lien d'exploitation pour ce composant.");
});

test("refused: the text of today", () => {
  const w = tab({ operations: null });
  expect(w.find("a").exists()).toBe(false);
  expect(w.text()).toContain("Réservé : cette dimension n'est lisible que par l'équipe propriétaire");
});

test("an operator of before RFC 0018: its one link, titled Supervision", () => {
  const w = tab({ operations: { alerts: [], alertsTruncated: 0, alertsUnmatched: 0, alertConditions: [], alertSources: [], changes: [], changeConditions: [], dashboardUrl: "https://cs.weebo.poc/s", links: [] } });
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

// RFC 0017 §4.5: « Ce qui a changé », after the alerts.
const C = "1e313a5f0c9b8a7d6e5f4a3b2c1d0e9f8a7b6c5d";
const change = {
  applications: ["weebo-portail"], source: "changelog" as const, via: "chart" as const, commit: C, trackedRef: "main",
  compareUrl: "https://git.weebo.poc/x/compare/v0.6.0...main",
  deployed: { title: "v0.6.0 - 2026-11-30", body: "Features\n- (catalog) technologies" },
  pending: [{ title: "v0.7.0 - 2026-11-30", body: "- (auth) come back" }], pendingTruncated: false,
};

test("changes: the deployed section, what waits, where it was read, a named region", () => {
  const w = tab({ operations: { ...ops, changes: [change] } });
  const s = w.get("section.changes");
  expect(s.attributes("aria-labelledby")).toBe("changes-title");
  expect(s.get("h4").text()).toBe("Ce qui a changé");
  const text = s.text();
  expect(text).toContain("Déployé · v0.6.0 - 2026-11-30");
  expect(text).toContain("Pas encore déployé · 1 version");
  expect(text).toContain("v0.7.0 - 2026-11-30");
  expect(text).toContain("Lu dans CHANGELOG.md.");
  expect(s.findAll(".body")[0]?.element.textContent).toContain("Features\n- (catalog)");
  expect(s.get("a").text()).toBe("Comparer 1e313a5…main sur la forge");
  expect(s.get("a").attributes("aria-label")).toBe("Comparer 1e313a5…main sur la forge (nouvel onglet)");
});

test("changes, path 1: « contient », never « déployé »; the link kept when nothing waits", () => {
  const w = tab({ operations: { ...ops, changes: [{ ...change, via: "commit", pending: [], compareUrl: "https://git.weebo.poc/x/compare/a...main" }] } });
  const text = w.get("section.changes").text();
  expect(text).toContain("Contient v0.6.0 - 2026-11-30 et les commits qui suivent (1e313a5)");
  expect(text).not.toContain("Déployé");
  expect(text).toContain("Rien d'autre au changelog ; des commits non publiés peuvent attendre.");
  expect(w.get("section.changes a").text()).toBe("Comparer 1e313a5…main sur la forge");
});

test("changes: the release fallback, no changelog, an unreadable file, the 5-plus cap", () => {
  const release = tab({ operations: { ...ops, changes: [{ ...change, source: "release", deployed: { title: "v0.7.0", body: "notes" }, pending: [] }] } });
  expect(release.get("section.changes").text()).toContain("Déployé · v0.7.0 (release de la forge : pas de CHANGELOG.md à ce commit)");
  expect(release.get("section.changes").text()).not.toContain("Lu dans CHANGELOG.md.");
  const none = tab({ operations: { ...ops, changes: [{ ...change, via: "commit", source: null, deployed: null, pending: [], trackedRef: "develop" }] } });
  expect(none.get("section.changes").text()).toContain("Aucun changelog : pas de CHANGELOG.md à 1e313a5.");
  const bad = tab({ operations: { ...ops, changeConditions: [{ reason: "ChangelogUnreadable", message: "CHANGELOG.md of x/y at 1e313a5: larger than 1 MiB" }] } });
  expect(bad.get("section.changes .refused").text()).toBe("Changelog illisible : CHANGELOG.md of x/y at 1e313a5: larger than 1 MiB");
  const five = Array.from({ length: 5 }, (_, i) => ({ title: `v1.${String(i)}`, body: "" }));
  const many = tab({ operations: { ...ops, changes: [{ ...change, pending: five, pendingTruncated: true }] } });
  expect(many.get("section.changes").text()).toContain("Pas encore déployé · 5 ou plus versions");
});

test("changes are text: markup and a hostile link stay inert", () => {
  const evil = { ...change, compareUrl: "javascript:alert(1)", deployed: { title: "<img src=x onerror=alert(1)>", body: "<script>alert(1)</script>" } };
  const w = tab({ operations: { ...ops, changes: [evil] } });
  const s = w.get("section.changes");
  expect(s.find("script").exists() || s.find("img").exists()).toBe(false);
  expect(s.text()).toContain("<script>alert(1)</script>");
  expect(s.find("a").exists()).toBe(false);
});

test("changes: nothing read (feature off), no section; refused, the one « Réservé »", () => {
  expect(tab().find("section.changes").exists()).toBe(false);
  const w = tab({ operations: null });
  expect(w.find("section.changes").exists()).toBe(false);
  expect(w.text().match(/Réservé/g)?.length).toBe(1);
});
