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
  expect(app.texts()).toContain("CPU utilization");
  expect(app.texts()).toContain("Memory");
});

test("filters the process table from the search box", async () => {
  const app = await open("./App.tsx", window);
  await app.type("id:search", "explorer");
  expect(app.texts()).toContain("No processes match the search");
});
