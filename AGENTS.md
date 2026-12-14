# AGENTS.md — RTaskManager developer guide

For anyone (human or AI) picking this project up: what it is, how to build and
verify it, how the UI is put together, and the traps that already cost hours.
Read §2 and §5 before touching code.

## 1. What this project is

A Windows 11–style Task Manager: every process, CPU / memory / disk / network /
GPU use, startup entries, services, users and connections in one native window.

It is a [Native Shell](https://nsh.dev) app: the window, layout and interaction
are **TSX** running on nsh's native engine, and everything that touches the
system is **Rust** in `ui/ext/rtaskmanager-native`, an nshm (nsh module) that
links `crates/rtm-core`.

```
ui/                     the nsh app: what `nsh run` builds and packages
├─ App.tsx              mount, <Window>, title bar, rail, page switch, overlays
├─ components.tsx       page heading, table head/frame, cell, card, icon font, toast
├─ lib/
│  ├─ state.ts          the only door to Rust: sampler JSON, polls, actions, toasts
│  ├─ nav.ts            page + details-pid signals (shared so menus can navigate)
│  ├─ types.ts          the JSON shape of rtm-types
│  ├─ format.ts         bytes, rates, durations, dates, tile colours
│  └─ theme.ts          Windows 11 palette for light and dark
├─ pages/               one file per page: processes, performance, apphistory,
│                       startup, services, users, connections, details, settings
└─ ext/rtaskmanager-native/    the Rust half: sampler threads, list caches, actions
crates/
├─ rtm-types/           plain data (Snapshot, ProcRow, ServiceItem, …) and Failure
└─ rtm-core/            sysinfo + PDH + SRUM + Win32: sampling and every action
locales/                the old JSON translation tables, kept for the port back
```

The UI never calls Win32: `lib/state.ts` reads JSON strings from the nshm.

## 2. Build, run, verify

```bash
nsh check ui          # cargo check the Rust half, then TypeScript 7 type check
nsh test ui           # headless: builds a runner, runs App.test.tsx
nsh run ui            # a real Win32 window, hot reload on save
nsh package ui --target windows   # .nsh/out/RTaskManager/ + .zip (+ .iss)
```

- The first `nsh test` / `nsh run` compiles nsh's core and the runner; it takes
  minutes. Later runs are seconds.
- `nsh` builds the crate with the `cargo` on `PATH`. On this machine that is the
  huacnlee wrapper, which nsh itself recommends — fine here, but a project that
  must use a specific toolchain has to pin it in the ext crate's
  `.cargo/config.toml`.
- `nsh check` is the fast loop: it catches Rust and TypeScript errors without
  building a window.
- `failed to remove ...\rtaskmanager.exe`: the previous window is still running;
  close it (or `taskkill /F /IM RTaskManager.exe`) and rebuild.

## 3. How the data gets to the screen

```
rtm-core::Sampler (thread, 1 s)  ──┐
rtm-core::win::list_* (thread, 5 s)├─► Shared { Mutex<String> }  ──► Monitor getters (JSON)
rtm-core::srum::query (thread)   ──┘                                  │
                                                            lib/state.ts polls 1 s
                                                                      │
                                                    signals: snapshot, services, startup,
                                                    connections, sessions, history, series
                                                                      │
                                                            pages read the signals
```

- `Monitor` (an nshm class) starts the threads in `new()`; module-level
  `new Monitor()` in `lib/state.ts` is the only instance.
- Getters are **not reactive**: `monitor.snapshot` is a Rust call. `state.ts`
  polls them on one `setInterval` and writes signals. Do not read a getter inside
  JSX — the compiler cannot see it change.
- Every action returns `{"ok":true}` or `{"ok":false,"key":"…","args":[…]}`;
  `act()` in `state.ts` turns the second into a toast. `key` is an English
  source string (see §7).
- Slow work (SRUM, a 1–2 s query) is a request: `requestHistory(range)` sets a
  flag, the Rust thread fills the cache, the next poll renders it.
- Process icons are PNG `data:` URLs built in Rust (`base64` + `image`), cached
  per executable on both sides; nsh decodes a `data:` URI once and caches it by
  digest.

## 4. UI structure

```
root (column, flex_1, backgroundColor = palette.page)
├─ TitleBar      52 px, desktop={{windowDrag:true}}, padding from titleBar().left/.right
│                app mark + name, centred search <Input>, "run new task"
├─ row
│  ├─ Rail       56 px, 44 px icon buttons, active = tint + subtle fill
│  └─ page       56 px heading band (title + actions) + the page body
├─ RailOverlay   300 px flyout with the same items and its own toggle
├─ RunTaskDialog
└─ Toast
```

- The window is a real Win32 window with `titleBar: { style: "hidden", height: 52 }`.
  Windows keeps drawing the caption buttons: inset the bar by `titleBar().right`
  instead of drawing your own (`desktop={{ windowControl: "close" }}` exists for
  platforms where the app draws them).
- Icons are Segoe Fluent Icons glyphs in `components.tsx`'s `GLYPH` map, drawn
  with `fontFamily: "Segoe Fluent Icons"`. The codes were picked by rendering the
  font, not guessed: E71D list, E9D9 chart, E917 clock, E74A arrow, E716 people,
  E90F wrench, E909 globe, E713 gear, E721 search, E710 plus.
- Tables are `<TableHead>` + `<List>`; `Column.width = 0` means "flexible".
  Every table sits in `<TableFrame>`, one border and one radius, header band
  capped into the top edge — the same surface on every page.
- Resource columns are heat-washed: `wash(page, heat, amount)` with `amount`
  scaled to the largest visible value, nothing below 4 %.
- Charts are `<Canvas>` with a `draw` closure that reads the series signal; the
  canvas re-records when a signal it read changes.

## 5. Traps (each one already cost time)

1. **nshm functions take owned values.** `#[module]` / `#[class]` methods cannot
   take `&str` (the macro fails with "a module function takes values"); take
   `String` and pass `&value` to `rtm-core`. TS sees camelCase
   (`set_efficiency` → `setEfficiency`, `history_request` → `historyRequest`).
   The generated `.nsh/types/rtaskmanager-native.d.ts` is the contract.
2. **`key` is not a prop.** Do not put `key={…}` on a `<View>` — TS rejects it.
3. **`numberOfLines` is a style, not a prop**: `style={{ numberOfLines: 1 }}`.
   `selectable` is a View prop, not a Text style.
4. **`List` recycles cells.** Never create a signal inside a row; read the item
   accessor inside JSX (`item().name`) and keep per-row state in shared signals
   keyed by pid.
5. **The rail must keep its toggle reachable**: the flyout draws the same
   hamburger at its top, otherwise collapsing needs a click outside.
6. **A `<Canvas>` needs a size** from style or layout; without one it draws
   nothing.
6b. **The caption buttons sit on top of a hidden title bar**: pad the bar by
   `Math.max(titleBar().right, 138) + 10`, not `titleBar().right` — Windows
   reports 0 there on this build and an app button ends up under Close.
6c. **A "selected row" pane is a fixed-height bar** (`DetailsBar`, 56 px, fields
   in a horizontal `Scroll`). A wrapping card grows with its fields and eats the
   table; the page's table must keep its height.
6d. **Anything taller than the window scrolls.** Settings wraps its cards in a
   `<Scroll style={{flex:1}}>`; with a plain `flex: 1` View the last card is
   clipped and unreachable.
6f. **The rail's flyout keeps the rail's geometry**: 40 px header, 44 px rows,
   2 px gaps, a 44 px icon column inset by 6, `top: 52` so it never covers the
   caption buttons, plus a transparent backdrop beside it whose `onPress`
   collapses the rail. Any other rhythm makes the icons jump when it opens.
6e. **Layout is testable without a screenshot**: `app.layout(selector)` gives
   `{x, y, width, height, clipped}`; the suite asserts the details bar's height,
   the title bar clearing the caption buttons, and that settings scrolls.
7. **Process icons come from `icon_rgba` as BGRA** (`GetDIBits`); the nshm
   swaps to RGBA before PNG-encoding. Swapping the other way makes every icon
   red/blue.
8. **A null `PWSTR` is an access violation**: service descriptions and WTS
   strings are nullable — `rtm-core` guards with `is_null()`; keep it that way.
9. **CPU percentages**: `sysinfo::Process::cpu_usage()` is per-core; machine-wide
   is `cpu_usage() / cpu_count`. Never multiply by 100 again.
10. **Memory**: `Process::memory()` is the working set; Task Manager shows the
    *private* working set, read from `NtQuerySystemInformation` (entry offset +8).
11. **Only one thread may own the sampler.** `Sampler::new()` twice gives two CPU
    baselines and nonsense percentages.
12. **`Bitmap`/PS5.1 style YAML**: the CI workflow's PowerShell blocks stay plain
    ASCII.
13. **A component body is untracked.** `const active = page() === props.id` in a
    component body reads the signal *once*, forever; the component never runs
    again. Read signals inside JSX expressions (`style={{ color: page() === id
    ? a : b }}`) or inside a `computed`, and for a page switch put the
    conditional in the parent's JSX (`{page() === "performance" ? <P /> : …}`),
    not inside a `<CurrentPage />` that switches in its body.
14. **`nsh test` opens a phone-sized viewport** (390×844) unless the test says
    otherwise: pass `{ width: 1000, height: 700, platform: "windows" }` to
    `open()`, or every table clips and the heading looks missing.
15. **`Sampler` is not `Send`**: build it inside the sampler thread, and let the
    UI poll every ~100 ms until `procs` is non-empty before settling on the
    sampling interval — otherwise the first frame shows an empty table.
16. **The app's `eprintln!` reaches `nsh test`'s output but not `nsh run`'s**,
    so a diagnostic print is a debugging tool for the headless loop only.

## 6. Windows data semantics (unchanged from the gpui build)

- Grouping by full executable path; `count > 1` becomes an expandable group row.
- `Apps` section: `has_window` (visible, titled, non-tool, non-cloaked top-level
  window) and not a host process (`conhost`, `csrss`, `dwm`, `RuntimeBroker`, …).
  The `(N)` counts groups, not processes.
- GPU: one PDH query for `\GPU Engine(*)\Utilization Percentage`, summed per
  `pid_N_…` instance, clamped to 100. Adapter name/driver/memory come from the
  display class registry key.
- App history is SRUM, not a local database: `srumapi.dll` → `SruQueryStatsEx`,
  provider 1 (CPU, 100 ns units) and provider 0 (network, bytes, metered flag).
- Startup entries are toggled through `Explorer\StartupApproved\Run`
  (`0x02` enabled / `0x03` disabled), never by moving the value.
- Sessions come from WTS; the app refuses to disconnect/sign off its own session
  (Rust checks `current_session_id()`).

## 7. Internationalisation

- `ui/locales/*.json` (nsh reads `locales/` beside `nsh.json`), one file per
  language, keys are the **English source text**. `en.json` maps every key to
  itself, so English is a translation like the others and no key ever falls back
  to `<locale>.<key>`.
- Placeholders are `%{0}`, `%{1}`… in the order the call site passes them, in the
  locale files *and* in the Rust keys: `Failure::key` carries that same template,
  and `Failure::english()` / the UI's `tr()` fill it. Never write `{}` in a new
  key.
- In TSX: `t("End task")` for a literal, `tr(key, ...args)` for a key known only
  at run time (a `Failure` from Rust, an OS status). `t` needs an options object
  (`t("k", { 0: value })`), which is why parameters go through `tr`.
- Never call `t()` at module scope for a value that has to follow the language:
  a component body is untracked and a module constant is evaluated once. Column
  definitions are `function columns()` returning them, nav items are
  `navItems()`, and the label is read inside JSX.
- The language is a setting (`settings().language`, `null` = follow Windows) and
  applies through `applyLocale()`, which calls `setLocale`.
- Windows' own status words (`Running`, `Established`, …) are keys too, so
  `trStatus()` translates them without a table of its own.
- `nsh check` warns about a locale that misses a key or mismatches a `%{0}`;
  keep the files level with `en.json`.

## 8. Elevation and updates

- `Actions.isElevated()` is the token check; the ETW session and the
  `Diagnostics-Performance` query both need it.
- "Restart elevated" runs the exe through `ShellExecuteW("runas")` and the nshm
  quits the old instance 400 ms later, so one window is left.
- "Always start elevated" creates a scheduled task (`RTaskManagerElevated`,
  `ONLOGON`, `RL HIGHEST`) through `schtasks /Create`, itself run with `runas`:
  one UAC prompt per change. `Actions.startsElevated()` queries the task, and
  the Settings page re-reads it 1.5 s after a change.
- Updates use nsh's own updater (`nsh/updater`): `checkForUpdate` reads the
  manifest from `nsh.json` `updater.github`, `downloadUpdate` + `installAndRestart`
  replace the packaged app. Signing uses the key in `keys/` — `update.pub` is in
  `nsh.json`, `update.secret` is gitignored and belongs in the `UPDATE_KEY`
  repository secret. A development run resolves `checkForUpdate()` to `null`.
- Releasing: the tag workflow stamps the version into `ui/nsh.json`, ensures
  Inno Setup 6 is present, then `nsh package ui --target windows` writes the
  directory, `RTaskManager.zip`, `RTaskManager.iss` and `RTaskManager-setup.exe`.
  The release carries `RTaskManager-<version>-windows-x86_64.zip` (portable
  copy, also the updater archive), `RTaskManager-<version>-setup.exe`,
  `latest.json` + `latest.json.sig` from `nsh update-manifest` and a matching
  `latest.yml`. Run `nsh update-manifest` from the repo root with `--entry ui
  --key update.secret -o .nsh/out --base-url …`: its defaults are the current
  directory and no nsh.json, so without them it fails to sign or writes nowhere.
  nsh has no single-file exe: the portable build is the zip (exe + `nsh/`).

## 9. Commits

[Conventional Commits](https://www.conventionalcommits.org), English only:
`<type>(<scope>): <subject>` (imperative, lowercase, ≤ 50 chars), body wrapped at
72 explaining *why*. Scopes: `ui`, `pages`, `ext`, `core`, `types`, `docs`, `ci`.
One commit = one logical change; `git add <path>`, never `git add -A`; ask before
pushing, rebasing or deleting branches.

## 10. TODO

- The ETW IPv6/UDP event ids are grouped with IPv4/TCP by parity; verify the
  totals against `Get-NetTCPConnection` byte counters on a busy machine.
- The signature that `latest.json` carries has never been checked by a real
  release: publish one tagged build before trusting the updater.
- The About dialog links to the releases page; it does not self-update yet.
