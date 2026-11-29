import { mount } from "@vue/test-utils";
import { expect, test } from "vitest";
import App from "./App.vue";

test("the shell renders its title", () => {
  expect(mount(App).get("h1").text()).toBe("Weebo portail");
});
