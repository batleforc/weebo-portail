// The home page's shell (surface brief): « Aller à… » filters what the viewer
// can read and goes there by keyboard; the band and the meme come from
// /api/v1/daily and stay out of the way when there is nothing to show.
import { flushPromises, mount } from "@vue/test-utils";
import { expect, test, vi } from "vitest";
import CommandBar, { type Entry } from "./components/CommandBar.vue";
import DailyBand from "./components/DailyBand.vue";
import MemeWidget from "./components/MemeWidget.vue";
import HomePage from "./components/HomePage.vue";

const entries: Entry[] = [
  { kind: "project", label: "Weebo Dev Image", detail: "team-weebo/weebodevimage", href: "/projets/team-weebo/weebodevimage" },
  { kind: "workspace", label: "weebo-portail", detail: "En marche", href: "/workspaces/weebo-portail" },
  { kind: "brick", label: "Forgejo", detail: "platform", href: "/briques/catalog-public/forgejo" },
];

test("« Aller à… » reads once on focus, filters, and Enter goes to the active entry", async () => {
  const load = vi.fn(() => Promise.resolve(entries));
  const wrapper = mount(CommandBar, { props: { load }, attachTo: document.body });
  const input = wrapper.get("input[role='combobox']");
  await input.trigger("focus");
  await input.trigger("focus");
  await flushPromises();
  expect(load).toHaveBeenCalledTimes(1);
  expect(input.attributes("aria-expanded")).toBe("false");
  await input.setValue("weebo");
  const options = wrapper.findAll("[role='option']");
  expect(options.map((o) => o.get(".label").text())).toEqual(["Weebo Dev Image", "weebo-portail"]);
  expect(input.attributes("aria-expanded")).toBe("true");
  expect(input.attributes("aria-activedescendant")).toBe("command-option-0");
  await input.trigger("keydown", { key: "ArrowDown" });
  expect(wrapper.findAll("[role='option']")[1]?.attributes("aria-selected")).toBe("true");
  await input.trigger("keydown", { key: "Enter" });
  expect(window.location.pathname).toBe("/workspaces/weebo-portail");
  expect(wrapper.get<HTMLInputElement>("input").element.value).toBe("");
  wrapper.unmount();
});

test("« Aller à… »: nothing found says so; a failed read is tried again on the next focus", async () => {
  const load = vi.fn<() => Promise<Entry[]>>().mockRejectedValueOnce(new Error("down")).mockResolvedValue(entries);
  const wrapper = mount(CommandBar, { props: { load } });
  const input = wrapper.get("input");
  await input.trigger("focus");
  await flushPromises();
  await input.setValue("zzz");
  expect(wrapper.text()).toContain("Aucun résultat.");
  await input.trigger("focus");
  await flushPromises();
  expect(load).toHaveBeenCalledTimes(2);
});

test("the band is text; the meme carries its alternative text and walks the list", async () => {
  const band = mount(DailyBand, { props: { message: "<b>maintenance</b>", by: "l'admin" } });
  expect(band.text()).toContain("<b>maintenance</b>");
  expect(band.text()).toContain("posté par l'admin");
  expect(band.find("p b").exists()).toBe(false);
  const memes = [
    { src: "/daily/memes/a.png", alt: "premier", by: "team weebo" },
    { src: "/daily/memes/b.png", alt: "second", by: null },
  ];
  const meme = mount(MemeWidget, { props: { memes } });
  const first = meme.get("img").attributes("alt");
  expect(["premier", "second"]).toContain(first);
  await meme.get("button").trigger("click");
  expect(meme.get("img").attributes("alt")).not.toBe(first);
  expect(mount(MemeWidget, { props: { memes: [] } }).find("img").exists()).toBe(false);
  expect(mount(MemeWidget, { props: { memes: memes.slice(0, 1) } }).find("button").exists()).toBe(false);
});

// RFC 0018 decision 7: bricks in bad health change neither the verdict nor « le plus urgent ».
test("the verdict does not change with bricks in bad health", () => {
  const props = {
    workspaces: { namespace: "dev-ws-max", cheUrl: "https://cde.dev.weebo.poc", items: [], truncated: false },
    rows: [],
    blocksTruncated: false,
    projects: [],
    updatedAt: undefined,
    memes: [],
  };
  const calm = mount(HomePage, { props: { ...props, bricks: [] } }).get(".verdict").text();
  const sick = mount(HomePage, {
    props: { ...props, bricks: [{ namespace: "catalog-public", name: "dex", title: "dex", owner: "x", sync: "OutOfSync", health: "Degraded" }] },
  }).get(".verdict").text();
  expect(sick).toBe(calm);
  expect(sick).toContain("Rien ne demande votre attention.");
});
