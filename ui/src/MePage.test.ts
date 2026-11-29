import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import type { Identity } from "./client";
import MePage from "./components/MePage.vue";

const identity: Identity = {
  email: "max@weebo.internal",
  username: "batleforc",
  sub: "abc",
  groups: ["weebo_admin"],
  expiresAt: "2026-11-29T22:00:00Z",
  cluster: { username: "labsso:max@weebo.internal", groups: [] },
};

test("the token's groups and the cluster's are shown apart", () => {
  const text = mount(MePage, { props: { identity } }).text();
  expect(text).toContain("weebo_admin");
  expect(text).toContain("labsso:max@weebo.internal");
  // The token has a group, the cluster kept none: said, not left blank.
  expect(text).toContain("Aucun groupe");
});

test("a cluster that did not answer is said, and claims not sent too", () => {
  const text = mount(MePage, { props: { identity: { ...identity, username: null, cluster: null } } }).text();
  expect(text).toContain("Le cluster n'a pas répondu");
  expect(text).toContain("Non transmis");
});
