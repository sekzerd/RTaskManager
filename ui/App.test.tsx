// `nsh test` opens the real app headless: the shell renders, the sampler
// starts in Rust, and the rail switches pages. The viewport is a desktop
// window's, not the phone-sized default, or the tables would clip.
import { expect, open, test } from "nsh/test";

const window = { width: 1000, height: 700, platform: "windows" as const };

test("opens on the process table", async () => {
  const app = await open(".", window);
  expect(app.texts()).toContain("RTaskManager");
  expect(app.texts()).toContain("Processes");
  expect(app.texts()).toContain("Name");
  expect(app.texts()).toContain("Memory");
  // The sampler runs on its own thread; its first snapshot lands shortly
  // after the app mounts, so wait for the count instead of racing it.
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
  const app = await open(".", window);
  await app.press("label:Performance");
  expect(app.texts()).toContain("Performance");
  expect(app.texts()).toContain("CPU Utilization");
  expect(app.texts()).toContain("Memory");
});

test("shows the CPU's cores and caches on the performance page", async () => {
  const app = await open(".", window);
  await app.press("label:Performance");
  const texts = app.texts();
  expect(texts).toContain("Physical cores");
  expect(texts).toContain("L1 cache");
  expect(texts).toContain("L2 cache");
  expect(texts).toContain("L3 cache");
  // A real cache size, not the empty placeholder: "16 × 48 KB".
  expect(texts.some((text) => /\d+ × [\d.]+ [KMG]B/.test(text))).toBe(true);
});

test("shows the hardware inventory on the performance page", async () => {
  const app = await open(".", window);
  await app.press("label:Performance");

  // Memory: the module type and how many slots are used.
  await app.press("text:Memory >> nth=0");
  let texts = app.texts();
  expect(texts).toContain("Memory type");
  // A CI VM may not expose SMBIOS modules, in which case the page shows "—".
  expect(texts.some((text) => /DDR\d|LPDDR\d|—/.test(text))).toBe(true);
  expect(texts.some((text) => /^\d+ \/ \d+$/.test(text))).toBe(true);

  // Disk: the model, the file system and a usage percentage. On a CI VM the
  // volume's file system may be unknown ("—").
  await app.press("text:Disk >> nth=0");
  texts = app.texts();
  expect(texts).toContain("Model");
  expect(texts.some((text) => /NTFS|FAT32|exFAT|ReFS|—/.test(text))).toBe(true);
  expect(texts.some((text) => /\d+%/.test(text))).toBe(true);

  // Network: an adapter with its address, MAC and DHCP state when WMI reports
  // one; a CI VM may list no adapters, so only the count is guaranteed.
  await app.press("text:Network >> nth=0");
  texts = app.texts();
  expect(texts).toContain("Adapters");
  if (texts.includes("IP address")) {
    expect(texts.some((text) => /\d+\.\d+\.\d+\.\d+/.test(text))).toBe(true);
    expect(texts.some((text) => /([0-9A-F]{2}:){5}[0-9A-F]{2}/i.test(text))).toBe(true);
    expect(texts).toContain("DHCP");
  }
});

test("shows the administrator settings", async () => {
  const app = await open(".", window);
  await app.press("label:Settings");
  expect(app.texts()).toContain("Administrator");
  expect(app.texts()).toContain("Restart elevated");
  expect(app.texts()).toContain("Always start elevated");
});

test("filters the process table from the search box", async () => {
  const app = await open(".", window);
  await app.type("id:search", "zzz-no-such-process-zzz");
  expect(app.texts()).toContain("No processes match the search");
});

test("speaks the language it is opened in", async () => {
  const app = await open(".", { ...window, locale: "zh-CN" });
  expect(app.texts()).toContain("进程");
  expect(app.texts()).toContain("结束任务");
});

test("has no details pane under the process table", async () => {
  const app = await open(".", window);
  let name = "";
  for (let attempt = 0; attempt < 40 && !name; attempt += 1) {
    name = app.texts().find((text) => /\.exe$/i.test(text)) ?? "";
    if (!name) await new Promise((resolve) => setTimeout(resolve, 50));
  }
  expect(name).not.toBe("");
  await app.press(`text:${name} >> nth=0`);
  expect(app.layout("id:details-bar")).toBe(null);
});

test("opens the sidebar without moving any icon vertically", async () => {
  const app = await open(".", window);
  const ids = [
    "processes",
    "performance",
    "apphistory",
    "startup",
    "users",
    "services",
    "connections",
    "details",
    "settings",
  ];
  const rail = ids.map((id) => app.layout(`id:rail-${id}`));
  expect(rail.every((box) => box !== null)).toBe(true);

  await app.press("id:rail-toggle");
  expect(app.layout("id:rail-overlay")).not.toBe(null);

  ids.forEach((id, index) => {
    const open = app.layout(`id:overlay-${id}`);
    expect(open).not.toBe(null);
    // The row keeps its place: only the panel (and so the label) grows right.
    expect(open!.y).toBe(rail[index]!.y);
    expect(open!.height).toBe(rail[index]!.height);
  });

  await app.press("id:rail-backdrop");
  expect(app.layout("id:rail-overlay")).toBe(null);
});

test("keeps the title bar clear of the window buttons", async () => {
  const app = await open(".", window);
  const box = app.layout("id:titlebar-action");
  expect(box).not.toBe(null);
  expect(box!.x + box!.width).toBeLessThanOrEqual(window.width - 138);
});

test("scrolls the settings page", async () => {
  const app = await open(".", { width: 900, height: 520, platform: "windows" as const });
  await app.press("label:Settings");
  const before = app.layout("text:Download page of the project");
  expect(before === null || before.clipped).toBe(true);
  await app.scroll("id:settings-scroll", 1400);
  const after = app.layout("text:Download page of the project");
  expect(after).not.toBe(null);
  expect(after!.clipped).toBe(false);
});

test("lists Details under Connections on the rail", async () => {
  const app = await open(".", window);
  const connections = app.layout("id:rail-connections");
  const details = app.layout("id:rail-details");
  const settings = app.layout("id:rail-settings");
  expect(connections).not.toBe(null);
  expect(details).not.toBe(null);
  expect(settings).not.toBe(null);
  expect(details!.y).toBeGreaterThan(connections!.y);
  expect(details!.y).toBeLessThan(settings!.y);
});

test("switches the theme color from the settings page", async () => {
  const app = await open(".", window);
  expect(app.viewStyle("id:app-mark")!.backgroundColor).toBe("#ca5010ff");
  await app.press("label:Settings");
  expect(app.texts()).toContain("Theme color");
  const order = ["orange", "blue", "teal", "green", "purple", "pink", "red"];
  for (const id of order) {
    expect(app.layout(`id:theme-color-${id}`)).not.toBe(null);
  }
  for (let index = 1; index < order.length; index += 1) {
    const previous = app.layout(`id:theme-color-${order[index - 1]}`)!;
    const current = app.layout(`id:theme-color-${order[index]}`)!;
    expect(current.x).toBeGreaterThan(previous.x);
  }
  await app.press("id:theme-color-purple");
  expect(app.viewStyle("id:app-mark")!.backgroundColor).toBe("#8764b8ff");
  expect(app.accessibility("id:theme-color-purple")!.checked).toBe("true");
  expect(app.storage()["settings"]).toContain('"themeColor":"purple"');

  // A stored accent is applied on the next start, in either appearance.
  const light = await open(".", {
    ...window,
    storage: { settings: JSON.stringify({ themeColor: "green" }) },
  });
  expect(light.viewStyle("id:app-mark")!.backgroundColor).toBe("#107c10ff");
  const dark = await open(".", {
    ...window,
    colorScheme: "dark",
    storage: { settings: JSON.stringify({ themeColor: "purple" }) },
  });
  expect(dark.viewStyle("id:app-mark")!.backgroundColor).toBe("#c3a6f0ff");
});

test("inverts text on highlighted controls in both appearances", async () => {
  // A selected tab is filled with the accent: its text flips to the
  // accent's foreground, white on the dark light-theme accents and dark ink
  // on the light dark-theme ones.
  const light = await open(".", window);
  await light.press("label:App history");
  expect(light.spanStyle("text:Last 24 hours").color).toBe("#ffffffff");
  expect(light.spanStyle("text:Last 7 days").color).toBe("#1a1a1aff");

  const dark = await open(".", {
    ...window,
    storage: { settings: JSON.stringify({ appearance: "dark" }) },
  });
  await dark.press("label:App history");
  expect(dark.spanStyle("text:Last 24 hours").color).toBe("#1f140cff");
  expect(dark.spanStyle("text:Last 7 days").color).toBe("#ffffffff");
  await dark.press("label:Settings");
  expect(dark.spanStyle("text:Dark theme >> nth=0").color).toBe("#1f140cff");
  expect(dark.spanStyle("text:Light theme >> nth=0").color).toBe("#ffffffff");
});

test("shows header-only column dividers that take the accent on hover", async () => {
  const app = await open(".", window);
  await app.press("label:Services");
  const header = app.layout("id:colhead-pid")!;
  const divider = app.layout("id:col-divider-pid")!;
  expect(Math.round(divider.height)).toBe(Math.round(header.height));
  expect(app.layout("id:col-divider-group")).toBe(null);
  expect(app.viewStyle("id:col-divider-pid")!.backgroundColor).toBe("#e3e3e3ff");

  await app.hover("id:colhead-pid");
  expect(app.viewStyle("id:col-divider-pid")!.backgroundColor).toBe("#ca5010ff");
  expect(app.viewStyle("id:col-divider-name")!.backgroundColor).toBe("#e3e3e3ff");
  await app.hover("id:colhead-status");
  expect(app.viewStyle("id:col-divider-pid")!.backgroundColor).toBe("#e3e3e3ff");
  expect(app.viewStyle("id:col-divider-status")!.backgroundColor).toBe("#ca5010ff");
});

test("applies the font settings to every page", async () => {
  const app = await open(".", {
    ...window,
    storage: {
      settings: JSON.stringify({
        fontFamily: "Georgia",
        fontSize: 16,
        fontWeight: 500,
        fontWidth: "wide",
      }),
    },
  });
  const style = app.spanStyle("text:RTaskManager >> nth=0");
  expect(Math.round(style.fontSize * 10) / 10).toBe(14.8);
  expect(style.fontWeight).toBe(500);
  expect(Math.round(style.letterSpacing * 10) / 10).toBe(0.6);
  expect(String(style.fontFamily ?? "")).toContain("Georgia");

  // The same weight and spacing follow into a process row, not only the title
  // bar; headings such as "Processes" keep their own semibold.
  expect(app.spanStyle("text:Processes >> nth=0").fontWeight).toBe(600);
  let name = "";
  for (let attempt = 0; attempt < 60 && !name; attempt += 1) {
    name = app.texts().find((text) => /\.exe$/i.test(text)) ?? "";
    if (!name) await new Promise((resolve) => setTimeout(resolve, 50));
  }
  expect(name).not.toBe("");
  const body = app.spanStyle(`text:${name} >> nth=0`);
  expect(body.fontWeight).toBe(500);
  expect(Math.round(body.letterSpacing * 10) / 10).toBe(0.6);
  expect(String(body.fontFamily ?? "")).toContain("Georgia");
});

test("changes the font settings from the settings page", async () => {
  const app = await open(".", window);
  await app.press("label:Settings");
  expect(app.texts()).toContain("Font size");
  expect(app.texts()).toContain("Font weight");
  expect(app.texts()).toContain("Font width");

  // Font size steps 13 → 15 and scales the title bar text with it.
  await app.press("id:font-size-up");
  await app.press("id:font-size-up");
  expect(app.texts()).toContain("15");
  expect(Math.round(app.spanStyle("text:RTaskManager >> nth=0").fontSize * 10) / 10).toBe(13.8);
  expect(app.storage()["settings"]).toContain('"fontSize":15');

  // Font weight dropdown.
  await app.press("id:font-weight-select");
  await app.press("id:font-weight-500");
  expect(app.spanStyle("text:RTaskManager >> nth=0").fontWeight).toBe(500);
  expect(app.storage()["settings"]).toContain('"fontWeight":500');

  // Font width segmented control.
  await app.press("text:Wide");
  expect(Math.round(app.spanStyle("text:RTaskManager >> nth=0").letterSpacing * 10) / 10).toBe(0.6);

  // Interface font: the picker lists the installed system fonts (no search
  // field) and the chosen family reaches the title bar and the process rows.
  await app.press("id:font-select");
  expect(app.layout("id:font-search")).toBe(null);
  await app.press("text:Arial >> nth=0");
  expect(String(app.spanStyle("text:RTaskManager >> nth=0").fontFamily ?? "")).toContain("Arial");
  expect(app.storage()["settings"]).toContain('"fontFamily":"Arial"');
  // Every control on the settings page follows the chosen family too.
  for (const label of ["Font size", "Font weight", "Font width", "Standard", "Behavior", "Follow system"]) {
    expect(String(app.spanStyle(`text:${label} >> nth=0`).fontFamily ?? "")).toContain("Arial");
  }
  await app.press("label:Processes");
  const row = app.texts().find((text) => /\.exe$/i.test(text)) ?? "";
  expect(row).not.toBe("");
  expect(String(app.spanStyle(`text:${row} >> nth=0`).fontFamily ?? "")).toContain("Arial");
});

test("toggles animations in settings, on by default", async () => {
  const app = await open(".", window);
  await app.press("label:Settings");
  expect(app.texts()).toContain("Animations");
  expect(app.accessibility("id:animations-toggle")!.checked).toBe("true");
  await app.press("id:animations-toggle");
  expect(app.accessibility("id:animations-toggle")!.checked).toBe("false");
  expect(app.storage()["settings"]).toContain('"animations":false');

  const reopened = await open(".", {
    ...window,
    storage: { settings: JSON.stringify({ animations: false }) },
  });
  await reopened.press("label:Settings");
  expect(reopened.accessibility("id:animations-toggle")!.checked).toBe("false");
});

test("scrolls wide tables sideways and keeps columns apart", async () => {
  const app = await open(".", { ...window, width: 640, height: 620 });

  // Services: nearby headers do not touch, and the row scrolls sideways.
  await app.press("id:rail-services");
  await app.waitFor("id:services-scroll");
  const pid = app.layout("text:PID >> nth=0")!;
  const description = app.layout("text:Description >> nth=0")!;
  expect(pid.x + pid.width).toBeLessThanOrEqual(description.x);
  const serviceName = app.layout("text:Name >> nth=0")!;
  await app.scroll("id:services-scroll", 400);
  const serviceNameAfter = app.layout("text:Name >> nth=0")!;
  expect(serviceNameAfter.x).toBeLessThan(serviceName.x);

  // Connections: same table shell, its own horizontal scroller.
  await app.press("id:rail-connections");
  await app.waitFor("id:connections-scroll");
  const local = app.layout("text:Local address >> nth=0")!;
  await app.scroll("id:connections-scroll", 400);
  const localAfter = app.layout("text:Local address >> nth=0")!;
  expect(localAfter.x).toBeLessThan(local.x);

  // Details: the last columns are off screen at this width and scroll into view.
  await app.press("id:rail-details");
  await app.waitFor("id:details-scroll");
  const detailsName = app.layout("text:Name >> nth=0")!;
  await app.scroll("id:details-scroll", 900);
  const detailsNameAfter = app.layout("text:Name >> nth=0")!;
  expect(detailsNameAfter.x).toBeLessThan(detailsName.x);
  const started = app.layout("text:Started >> nth=0")!;
  expect(started.clipped).toBe(false);
});

test("moves and resizes columns by dragging, and remembers it", async () => {
  const app = await open(".", window);
  await app.press("label:Services");

  // Drag the PID column's edge 40 points right.
  const pidBefore = app.layout("id:colhead-pid")!;
  await app.drag("id:colresize-pid", { x: 40, y: 0 });
  const pidAfter = app.layout("id:colhead-pid")!;
  expect(Math.round(pidAfter.width)).toBe(Math.round(pidBefore.width) + 40);

  // Drag the Status column left into the Description column's place.
  const statusBefore = app.layout("id:colhead-status")!;
  const descriptionBefore = app.layout("id:colhead-description")!;
  const center = (box: { x: number; width: number }) => box.x + box.width / 2;
  await app.drag("id:colhead-status", {
    x: Math.round(center(descriptionBefore) - center(statusBefore)),
    y: 0,
  });
  const statusAfter = app.layout("id:colhead-status")!;
  const descriptionAfter = app.layout("id:colhead-description")!;
  expect(statusAfter.x).toBeLessThan(descriptionAfter.x);
  expect(statusAfter.x).toBeGreaterThan(pidAfter.x);

  // The rows follow the new order: the first "Running" sits under Status.
  const running = app.layout("text:Running >> nth=0")!;
  expect(running.x).toBeGreaterThanOrEqual(statusAfter.x);
  expect(running.x).toBeLessThanOrEqual(statusAfter.x + statusAfter.width);

  // Stored order and width come back on the next start.
  await app.wait(50);
  const stored = app.storage()["columns:services"]!;
  expect(stored).toContain('"pid":');
  expect(stored).toContain('"status"');
  const reopened = await open(".", {
    ...window,
    storage: {
      "columns:services": JSON.stringify({
        order: ["status", "name", "pid", "description", "group"],
        widths: { pid: 130 },
      }),
    },
  });
  await reopened.wait(100);
  await reopened.press("label:Services");
  await reopened.wait(100);
  const restoredPid = reopened.layout("id:colhead-pid")!;
  const restoredStatus = reopened.layout("id:colhead-status")!;
  const restoredName = reopened.layout("id:colhead-name")!;
  expect(Math.round(restoredPid.width)).toBe(130);
  expect(restoredStatus.x).toBeLessThan(restoredName.x);
});

test("shows a floating column chip that follows the pointer while dragging", async () => {
  const app = await open(".", window);
  await app.press("label:Services");
  expect(app.layout("id:col-drag-ghost")).toBe(null);
  const before = app.layout("id:colhead-status")!;

  await app.dragAndHold("id:colhead-status", { x: -700, y: 80 });
  const ghost = app.layout("id:col-drag-ghost");
  expect(ghost).not.toBe(null);
  // It is drawn above the table frame (not clipped by the scroll view): even
  // dragged past the table's left edge and below the header it stays whole.
  expect(ghost!.x).toBeLessThan(70);
  expect(ghost!.y).toBeGreaterThan(before.y + 40);
  expect(ghost!.clipped).toBe(false);
  expect(Math.round(ghost!.width)).toBe(Math.round(before.width));
  expect(Math.round(ghost!.height)).toBe(34);
  await app.drop();
  expect(app.layout("id:col-drag-ghost")).toBe(null);
});

test("switches the language from the settings combobox", async () => {
  const app = await open(".", window);
  await app.press("label:Settings");
  expect(app.texts()).toContain("Follow system · English");
  expect(app.texts()).toContain("Language");
  await app.press("id:language-select");
  // The popup is a list of 32 px rows, not a wall of text: every language has
  // its own row, in order.
  const rows = ["system", "en", "de", "es", "fr", "ja", "ko", "zh-CN", "zh-TW"];
  const boxes = rows.map((row) => app.layout(`id:language-${row}`));
  expect(boxes.every((box) => box !== null)).toBe(true);
  expect(boxes.every((box) => box!.height === 32)).toBe(true);
  expect(boxes[8]!.y).toBeGreaterThan(boxes[0]!.y);
  await app.press("text:简体中文");
  expect(app.texts()).toContain("设置");
  expect(app.texts()).toContain("简体中文");
});

test("keeps the process name column flexible after it is dragged", async () => {
  const app = await open(".", window);
  await app.waitFor("id:processes-scroll");
  const before = app.layout("id:colhead-name")!;
  await app.drag("id:colresize-name", { x: 40, y: 0 });
  const after = app.layout("id:colhead-name")!;
  expect(Math.round(after.width)).toBe(Math.round(before.width) + 40);
  expect(app.storage()["columns:processes"]).toContain('"name"');
  // The row spans the table, not a frozen width left behind by the drag.
  const row = app.layout("id:colhead-gpu")!;
  expect(row.y).toBeGreaterThan(0);
});

test("scales the interface from settings, following the system by default", async () => {
  const app = await open(".", window);
  await app.press("label:Settings");
  expect(app.texts()).toContain("Zoom");
  expect(app.texts()).toContain("Follow system");
  await app.press("id:zoom-select");
  for (const level of ["50", "75", "100", "125", "150", "200"]) {
    expect(app.layout(`id:zoom-${level}`)).not.toBe(null);
  }
  await app.press("id:zoom-150");
  await app.wait(50);
  expect(app.storage()["settings"]).toContain('"zoom":"150"');
  expect(app.texts()).toContain("150%");
  // Controls still take clicks after the root is scaled.
  await app.press("label:Processes");
  expect(app.texts()).toContain("Name");

  const reopened = await open(".", {
    ...window,
    storage: { settings: JSON.stringify({ zoom: "125" }) },
  });
  await reopened.press("label:Settings");
  expect(reopened.texts()).toContain("125%");
});

test("fills the window and keeps the settings icon at the bottom of the rail", async () => {
  const app = await open(".", window);
  const settings = app.layout("id:rail-settings")!;
  // The rail stretches to the bottom edge, with its 8 px padding below.
  expect(settings.y + settings.height).toBeGreaterThan(window.height - 24);
  expect(settings.y + settings.height).toBeLessThanOrEqual(window.height);

  // Leaving for another page keeps the rail's layout and the icon on screen.
  await app.press("label:Performance");
  const after = app.layout("id:rail-settings");
  expect(after).not.toBe(null);
  expect(Math.round(after!.y)).toBe(Math.round(settings.y));
  expect(after!.height).toBe(44);
});

test("shows GPU engine and memory charts on the performance page", async () => {
  const app = await open(".", window);
  await app.press("label:Performance");
  await app.press("text:GPU >> nth=0");
  const texts = app.texts();
  for (const label of [
    "3D",
    "Copy",
    "Video Encode",
    "Video Decode",
    "Dedicated GPU memory",
    "Shared GPU memory",
  ]) {
    expect(texts).toContain(label);
  }
});

// The GPU engine names are the counters' own names: they stay English in every
// language instead of going through the translation tables.
test("keeps the GPU engine names in English in every language", async () => {
  const app = await open(".", { ...window, locale: "zh-CN" });
  await app.press("id:rail-performance");
  await app.press("text:GPU >> nth=0");
  const texts = app.texts();
  expect(texts).toContain("Copy");
  expect(texts).toContain("Video Encode");
  expect(texts).toContain("Video Decode");
  expect(texts).not.toContain("复制");
  expect(texts).not.toContain("视频编码");
  expect(texts).not.toContain("视频解码");
});

test("configures automatic updates, proxy and mirror in settings", async () => {
  const app = await open(".", window);
  await app.press("label:Settings");
  await app.scroll("id:settings-scroll", 1400);
  expect(app.texts()).toContain("Automatic updates");
  expect(app.accessibility("id:auto-update-toggle")!.checked).toBe("true");
  await app.press("id:auto-update-toggle");
  expect(app.storage()["settings"]).toContain('"autoUpdate":false');
  await app.type("id:proxy-input", "http://127.0.0.1:10808");
  await app.wait(450);
  await app.type("id:mirror-input", "https://ghfast.top/");
  await app.wait(450);
  const saved = app.storage()["settings"]!;
  expect(saved).toContain('"proxy":"http://127.0.0.1:10808"');
  expect(saved).toContain('"githubMirror":"https://ghfast.top/"');
});

test("keeps combobox popups aligned with their trigger at every zoom", async () => {
  const app = await open(".", {
    ...window,
    storage: { settings: JSON.stringify({ zoom: "125" }) },
  });
  await app.press("label:Settings");
  const trigger = app.layout("id:zoom-select")!;
  await app.press("id:zoom-select");
  const first = app.layout("id:zoom-system")!;
  expect(first.x).toBeGreaterThan(trigger.x);
  expect(first.x).toBeLessThan(trigger.x + 10);
  expect(first.y).toBeGreaterThan(trigger.y + trigger.height);
  expect(first.y).toBeLessThan(trigger.y + trigger.height + 16);
  expect(first.width).toBeGreaterThan(trigger.width - 14);
  expect(first.width).toBeLessThan(trigger.width);
});
