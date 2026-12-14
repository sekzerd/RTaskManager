// `nsh test` opens the real app headless: the shell renders, the sampler
// starts in Rust, and the rail switches pages. The viewport is a desktop
// window's, not the phone-sized default, or the tables would clip.
import { expect, open, test } from "nsh/test";

const window = { width: 1000, height: 700, platform: "windows" as const };

test("opens on the process table", async () => {
  const app = await open("./App.tsx", window);
  expect(app.texts()).toContain("RTaskManager");
  expect(app.texts()).toContain("Processes");
  expect(app.texts()).toContain("Name");
  expect(app.texts()).toContain("Memory");
  // The sampler runs in the nshm on its own thread; its first snapshot lands
  // shortly after the module loads, so wait for the count instead of racing it.
  let counted = false;
  for (let attempt = 0; attempt < 60 && !counted; attempt += 1) {
    counted = app
      .texts()
      .some((text) => /^\d+ processes$/.test(text) && text !== "0 processes");
    if (!counted) await new Promise((resolve) => setTimeout(resolve, 50));
  }
  expect(counted).toBe(true);
});

test("switches to the performance page", async () => {
  const app = await open("./App.tsx", window);
  await app.press("label:Performance");
  expect(app.texts()).toContain("Performance");
  expect(app.texts()).toContain("CPU Utilization");
  expect(app.texts()).toContain("Memory");
});

test("shows the administrator settings", async () => {
  const app = await open("./App.tsx", window);
  await app.press("label:Settings");
  expect(app.texts()).toContain("Administrator");
  expect(app.texts()).toContain("Restart elevated");
  expect(app.texts()).toContain("Always start elevated");
});

test("filters the process table from the search box", async () => {
  const app = await open("./App.tsx", window);
  await app.type("id:search", "zzz-no-such-process-zzz");
  expect(app.texts()).toContain("No processes match the search");
});

test("speaks the language it is opened in", async () => {
  const app = await open("./App.tsx", { ...window, locale: "zh-CN" });
  expect(app.texts()).toContain("进程");
  expect(app.texts()).toContain("结束任务");
});

test("has no details pane under the process table", async () => {
  const app = await open("./App.tsx", window);
  let name = "";
  for (let attempt = 0; attempt < 40 && !name; attempt += 1) {
    name = app.texts().find((text) => /\.exe$/i.test(text)) ?? "";
    if (!name) await new Promise((resolve) => setTimeout(resolve, 50));
  }
  expect(name).not.toBe("");
  await app.press(`text:${name} >> nth=0`);
  expect(app.layout("id:details-bar")).toBe(null);
});

test("opens the sidebar in line with the rail and closes on the page", async () => {
  const app = await open("./App.tsx", window);
  const rail = app.layout("id:rail-performance");
  expect(rail).not.toBe(null);
  await app.press("id:rail-toggle");
  const overlay = app.layout("id:overlay-performance");
  expect(overlay).not.toBe(null);
  expect(overlay!.x).toBe(rail!.x);
  expect(overlay!.y).toBe(rail!.y);
  expect(overlay!.height).toBe(rail!.height);
  await app.press("id:rail-backdrop");
  expect(app.layout("id:rail-overlay")).toBe(null);
});

test("keeps the title bar clear of the window buttons", async () => {
  const app = await open("./App.tsx", window);
  const box = app.layout("id:titlebar-action");
  expect(box).not.toBe(null);
  expect(box!.x + box!.width).toBeLessThanOrEqual(window.width - 138);
});

test("scrolls the settings page", async () => {
  const app = await open("./App.tsx", { width: 900, height: 520, platform: "windows" as const });
  await app.press("label:Settings");
  const before = app.layout("text:Download page of the project");
  expect(before === null || before.clipped).toBe(true);
  await app.scroll("id:settings-scroll", 600);
  const after = app.layout("text:Download page of the project");
  expect(after).not.toBe(null);
  expect(after!.clipped).toBe(false);
});
