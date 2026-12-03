// batlehub-design « Preferences »: System | Clair | Sombre, stored as the
// preference and resolved on <html data-theme>; the popover gives the focus
// back to its trigger on Escape and says the change.
import { mount } from "@vue/test-utils";
import { beforeEach, expect, test } from "vitest";
import ThemeMenu from "./components/ThemeMenu.vue";

beforeEach(() => {
  localStorage.clear();
  delete document.documentElement.dataset.theme;
});

test("the theme is a stored preference of three states, resolved on <html>", async () => {
  const wrapper = mount(ThemeMenu, { attachTo: document.body });
  const trigger = wrapper.get("button[aria-controls='theme-pop']");
  expect(trigger.attributes("aria-expanded")).toBe("false");
  await trigger.trigger("click");
  expect(trigger.attributes("aria-expanded")).toBe("true");
  const cells = wrapper.findAll("[role='group'] button");
  expect(cells.map((c) => c.text())).toEqual(["Système", "Clair", "Sombre"]);
  expect(cells.map((c) => c.attributes("aria-pressed"))).toEqual(["true", "false", "false"]);
  expect(document.activeElement).toBe(cells[0]?.element);
  expect(wrapper.get(".note").text()).toMatch(/^Système suit votre appareil, actuellement (clair|sombre)\.$/);

  await cells[2]?.trigger("click");
  expect(localStorage.getItem("weebo-portail.theme")).toBe("dark");
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(cells.map((c) => c.attributes("aria-pressed"))).toEqual(["false", "false", "true"]);
  expect(wrapper.find(".note").exists()).toBe(false);
  expect(wrapper.get("[role='status']").text()).toBe("Thème : sombre.");

  // System stores the preference, not what it resolves to.
  await cells[0]?.trigger("click");
  expect(localStorage.getItem("weebo-portail.theme")).toBe("system");
  expect(["light", "dark"]).toContain(document.documentElement.dataset.theme);

  await wrapper.get(".theme").trigger("keydown", { key: "Escape" });
  expect(trigger.attributes("aria-expanded")).toBe("false");
  expect(document.activeElement).toBe(trigger.element);
  wrapper.unmount();
});

test("a click outside closes the popover; a stored choice is read back", async () => {
  localStorage.setItem("weebo-portail.theme", "light");
  const wrapper = mount(ThemeMenu, { attachTo: document.body });
  await wrapper.get("button[aria-controls='theme-pop']").trigger("click");
  expect(wrapper.findAll("[role='group'] button").map((c) => c.attributes("aria-pressed"))).toEqual(["false", "true", "false"]);
  document.body.click();
  await wrapper.vm.$nextTick();
  expect(wrapper.get("button[aria-controls='theme-pop']").attributes("aria-expanded")).toBe("false");
  wrapper.unmount();
});
