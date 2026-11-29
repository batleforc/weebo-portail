import { expect, test } from "vitest";
import type { ProjectCheck } from "./client";
import { CODE_CHECKS, countChecks, phraseOf, sortChecks } from "./health";

const check = (name: string, value: ProjectCheck["value"], reason = "Degraded"): ProjectCheck => ({ name, value, reason, message: "" });

test("unknown is counted apart, never as good", () => {
  expect(countChecks([check("a", "todo"), check("b", "unknown"), check("c", "ok")])).toEqual({ todo: 1, watch: 0, unknown: 1, ok: 1 });
});

test("to do first, then to watch, unknown, good", () => {
  const sorted = sortChecks([check("z", "ok"), check("y", "unknown"), check("x", "watch"), check("w", "todo")]);
  expect(sorted.map((c) => c.value)).toEqual(["todo", "watch", "unknown", "ok"]);
});

test("a check's sentence comes from its name and reason; an unknown reason stays a code", () => {
  expect(phraseOf(check("argocd", "todo")).gesture).toBe("ouvrir l'Application dans Argo CD");
  expect(phraseOf(check("argocd", "watch", "OutOfSync")).text).toContain("pas synchronisée");
  expect(phraseOf(check("argocd", "unknown", "Weird"))).toEqual({ text: "Weird" });
});

test("branch-protection (RFC 0010 §4.5): a fixed phrase per reason, Code tab", () => {
  expect(phraseOf(check("branch-protection", "todo", "Unprotected"))).toEqual({
    text: "la branche par défaut n'est pas protégée",
    gesture: "la protéger dans la forge",
  });
  expect(phraseOf(check("branch-protection", "ok", "Protected")).text).toBe("la branche par défaut est protégée");
  expect(phraseOf(check("branch-protection", "unknown", "NoAnswer")).text).toContain("ne dit pas");
  expect(CODE_CHECKS).toContain("branch-protection");
});
