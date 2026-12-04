// RFC 0017 §4.5 on a brick's card: « Déployée par <projet> », resolved in
// the browser against the projects the viewer lists (T7), absent otherwise.
import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import type { Brick, BrickDetail, ProjectSummary } from "./client";
import BrickCard from "./components/BrickCard.vue";

const brick: Brick = {
  namespace: "catalog-public",
  name: "forgejo",
  title: "forgejo",
  owner: "weebo_moderator",
  sync: "OutOfSync",
  health: "Healthy",
  link: null,
  revision: "3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5",
  deployedAt: "2026-12-02T12:10:04Z",
  deployedFrom: "git.batleforc.fr/batleforc/weebo-si",
};

const si: ProjectSummary = {
  namespace: "team-weebo",
  name: "weebo-si",
  title: "weebo-si",
  team: "weebo",
  ready: true,
  reason: null,
  forges: ["forgejo"],
  shared: false,
  description: null,
  type: null,
  lifecycle: null,
  head: null,
  checks: [],
  build: null,
  repoKeys: ["git.batleforc.fr/batleforc/weebo-si"],
  deploy: [{ name: "forgejo", state: "behind", version: "3f2a9c1", deployedAt: "2026-12-02T12:10:04Z" }],
};

function card(b: Brick, projects: ProjectSummary[]) {
  const detail: BrickDetail = { brick: b, namespace: "catalog-public", global: true, warnings: [], build: null, operations: null };
  return mount(BrickCard, { props: { detail, projects } }).get("#sec-deploiement");
}

test("the project that deploys it, with the state of its facet", () => {
  const sec = card(brick, [si]);
  expect(sec.text()).toContain("3f2a9c1 déployée le 02/12 à");
  expect(sec.text()).toContain("Déployée par weebo-si : en retard");
  expect(sec.get("a[href='/projets/team-weebo/weebo-si/deploiement']").text()).toContain("fiche de weebo-si");
});

test("left out of the 32: up to date when every one left out is, else not compared", () => {
  const dex = { ...brick, name: "dex", title: "dex" };
  expect(card(dex, [{ ...si, facetsOmitted: { total: 2, upToDate: 2 } }]).text()).toContain("Déployée par weebo-si : à jour");
  expect(card(dex, [{ ...si, facetsOmitted: { total: 2, upToDate: 1 } }]).text()).toContain("Déployée par weebo-si : non comparé");
});

test("T7: nothing for someone who does not list the project", () => {
  const sec = card(brick, []);
  expect(sec.text()).not.toContain("Déployée par");
  expect(sec.find("a[href^='/projets/']").exists()).toBe(false);
});
