# AGENTS.md — RTaskManager developer guide

For anyone (human or AI) picking this project up: what it is, how to build and
verify it, how the UI is put together, and the traps that already cost hours.
Read §2 and §5 before touching code.

## 1. What this project is

A Windows 11–style Task Manager: every process, CPU / memory / disk / network /
GPU use, startup entries, services, users and connections in one native window.

It is a [Native Shell](https://nsh.dev) app written entirely in **Rust**:
`ui/` is a Cargo crate whose root component `App` builds the whole window from
`nsh_core`'s elements and `nsh_base`'s behaviors, with no TSX or QuickJS in the
app itself. The platform data model lives in `crates/rtm-types`; the sampler,
PDH/SRUM/ETW readers and every Win32 action live in `crates/rtm-core`.

```
ui/                     the nsh Rust app: what `nsh run` builds and packages
├─ nsh.json             "rust": ".", "root": "App", updater source
├─ Cargo.toml           the app crate (`rtaskmanager`, depends on rtm-* by path)
├─ locales/             translation tables (JSON, English source keys)
└─ src/
   ├─ main.rs           `cargo run` entry: nsh-platform-* native backend
   ├─ lib.rs            module list + the native module that registers `App`
   ├─ app.rs            root component: window, boot, page fade, overlays
   ├─ shell.rs          title bar, rail + flyout, Run new task dialog, toast
   ├─ ui.rs             page heading, tool button, table head/frame (column drag,
   │                    resize, dividers, ghost), cells, proc icon, card, bar
   ├─ theme.rs          palette, accents, typography settings, motion helpers
   ├─ state.rs          sampler poll -> signals, series, toast, act(), icon cache
   ├─ settings.rs       persisted settings (Storage JSON) + apply()
   ├─ sys.rs            sampler/lists threads, cached lists, every system action
   ├─ format.rs         bytes, rates, durations, dates, tile colours
   ├─ nav.rs            page + details-pid globals (shared so menus can navigate)
   ├─ recycle.rs        services recycle bin: deleted-service store, worker, dialogs
   ├─ i18n.rs           tr()/tr_args() over nsh's translations, language table
   └─ pages/            one module per page: processes, performance, apphistory,
                        startup, services, users, connections, details, settings
crates/
├─ rtm-types/           plain data (Snapshot, ProcRow, ServiceItem, …) and Failure
└─ rtm-core/            sysinfo + PDH + SRUM + Win32: sampling and every action
```

The UI never calls Win32: `sys.rs` wraps `rtm-core` and returns typed values or
`Failure`s; everything else in `src/` is `nsh_core` elements and signals.

## 2. Build, run, verify

```bash
nsh check ui          # cargo check the app crate
nsh test ui           # headless: cargo test the crate, then App.test.tsx
nsh run ui            # a real Win32 window, hot reload on save
nsh package ui --target windows   # .nsh/out/RTaskManager/ + .zip (+ .iss)
```

- The app targets nsh 0.10: `nsh update` (run in `ui/`) raises `nsh-core`,
  `nsh-base` and the platform crates in `ui/Cargo.toml`, and `ui/Cargo.lock`
  pins the exact 0.10 patch. An nsh CLI from another series refuses to build
  the app until the requirements are raised the same way.
- The first `nsh test` / `nsh run` compiles nsh's core and the runner; it takes
  minutes. Later runs are seconds.
- `nsh` builds the crate with the `cargo` on `PATH`. On this machine that is the
  huacnlee wrapper, which nsh itself recommends — fine for nsh builds; for a
  direct `cargo check`/`cargo test` pin the rustup toolchain
  (`D:/SDK/rust/rustup/toolchains/.../bin/cargo.exe`); on this machine the
  `rustc` pin lives in `%CARGO_HOME%/config.toml` (the repo's
  `.cargo/config.toml` only carries the release size profile and is tracked).
- `nsh check` (or `cargo check` in `ui/`) is the fast loop; `cargo check` takes
  seconds once `ui/target` is warm and catches everything the UI needs.
- `failed to remove ...\rtaskmanager.exe`: the previous window is still running;
  close it (or `taskkill /F /IM RTaskManager.exe`) and rebuild.

## 3. How the data gets to the screen

```
rtm-core::Sampler (thread, interval)    ──┐
rtm-core::win::list_* (thread, 5 s)     ├─► sys::Shared { Mutex<Snapshot>, Mutex<Vec<_>>… }
rtm-core::srum::query (thread, on ask)  ──┘                │ typed values, no JSON
                                                           ▼
                                        state::poll_once() every interval (1 s default)
                                                           │ writes global signals:
                                                           │ snapshot, services, startup,
                                                           │ connections, sessions, history,
                                                           │ hardware, cpu/mem/disk/net/gpu
                                                           │ series, core_series
                                                           ▼
                                                 pages read the signals
```

- The threads start once per process from `sys::shared()` (`OnceLock<Arc<Shared>>`);
  `Sampler` is built inside the sampler thread because it is not `Send`.
- Every piece of shared UI state is a per-engine global (`nsh_core::global::<T>()`)
  created on first use, so each headless `open()` in the tests starts clean even
  though the process is reused. `global` signals notify on every `.set`.
- Shared state lives in small newtypes where a plain signal would collide
  (`global::<String>` twice is one slot) or needs a non-default initial value.
- Every action in `sys.rs` returns `rtm_types::Result<T>`; `state::act()` turns an
  `Err(Failure)` into a toast using `tr_args(&failure.key, &failure.args)`. `key`
  is an English source string (see §7).
- Slow work (SRUM, 1–2 s) is a request: `state::set_history_range()` sets
  `sys::request_history`, the thread fills the cache, the next poll renders it.
- Process icons are PNG `data:` URLs built in `sys::icon` (`base64` + `image`),
  cached per executable in a thread-local map plus `sys::Shared`'s own cache.

## 4. UI structure

```
root (column, flex_1, backgroundColor = palette.page)
├─ TitleBar      52 px, window_drag(true), padding from title_bar().left/.right
│                app mark + name, centred search Input, "run new task"
├─ row
│  ├─ Rail       56 px, 44 px icon buttons, active = tint + subtle fill
│  └─ page       56 px heading band (title + actions) + the page body
├─ RailOverlay   300 px flyout with the same items and its own toggle
├─ RunTaskDialog
└─ Toast
```

- `app.rs` owns the real window: `window().attributes(WindowAttributes { title_bar:
  { Hidden, height: 52 }, min_size: 780×520 })`. Windows keeps drawing the caption
  buttons over the right end of a hidden bar — inset the bar by
  `max(title_bar().right, 138) + 10`, not `title_bar().right` (Windows reports 0
  there on this build).
- Icons are Segoe Fluent Icons glyphs in `ui.rs`'s `glyph` module, drawn with
  `FONT_ICON`. The codes were picked by rendering the font, not guessed.
- Tables are `ui::table_head` + `list(...)`; `Column.width == 0` means flexible and
  `resolve_columns` turns it into a concrete width for the current viewport. Every
  table sits in `ui::table_frame`: one border, one radius, horizontal scroller,
  header band and the list. Column order/widths persist in Storage under
  `columns:<id>`.
- `table_head` reads columns from a `Memo<Vec<Column>>`; headers are an `each` keyed
  by column key, so a drag reorders cells in place; resize/divider/ghost are driven
  by touch claims (`claim_touches(TouchClaim::on_move()…)`, `on_responder_*`).
- Resource columns are heat-washed: `wash(page, heat, amount)` with `amount` scaled
  to the largest visible value, nothing below 4 %.
- Charts are `canvas(move || Painter::new()…)` reading the series signal and a size
  kept from `on_layout`; the canvas re-records when a signal it read changes.
- Text goes through `theme::ui_text(...)`: one `style_with` per text applies scaled
  size (`fs`), tracking, chosen family (`ui_font`), body weight and palette colour —
  all reactive. Headings use `Weight::Fixed(600)` so the body-weight setting does
  not flatten the hierarchy.
- Motion: `theme::transition_style` on `style_with` for `.motion(ms)` /
  `.motion_colors(ms)` transitions (hover/state changes), and `motion()` +
  `MotionPreset::*.spec().timing(...)` + `.bind_motion(&m)` for entrances (rail
  flyout, dialog backdrop/panel, toast, page fade). Transitions are gated by the
  Animations setting and `reduce_motion()`.

## 5. Traps (each one already cost time)

1. **A component body runs once, untracked.** Signals read directly in a page /
   component function body (`let active = page().get()` at the top) never update.
   Read them inside bindings: closures passed to `ui_text`, `.bg(move || …)`,
   `.style_with`, `computed(...)`, or `when(move || cond, …)` / `dynamic(move || …)`.
   `dynamic` re-runs its whole subtree when anything it read synchronously changes,
   so inside it keep live *values* behind closures and read only structure signals
   (`selected`, `per_core`) directly.
2. **`computed` needs `PartialEq`.** `ProcRow`, `ServiceItem`, `AppEntry`,
   `StartupItem` do not derive it: wrap rows in a small newtype with a manual
   `PartialEq` over the fields the UI shows (`ProcItem`, `ConnItem`, `ServiceRow`…)
   or the memo will not notify (all equal) or will not compile. Use `Deref` on the
   wrapper so `row.pid` still works.
3. **Closures passed to `IntoReactive` / events must be `Fn` + `'static`.** Moving a
   non-`Copy` capture (a `String`, a `Reactive`, an `Rc`) into one closure and using
   it again does not compile: wrap in `Rc<dyn Fn() -> T>` and `.clone()` per closure,
   or capture a `Copy` signal/memo instead.
4. **`global::<T>()` is typed by `TypeId`.** Two `global::<String>()` are the same
   slot; `global::<bool>()` defaults to false. Give each piece of state its own
   newtype with `Default` (`SearchQuery(String)` etc.).
5. **`text(...)` / `ui_text` returns `Text`, not a view**: it has no
   `.number_of_lines`? — it does; but `flex_basis` is called `.basis(…)` and
   `.flex_grow(…)` works. `answer` values (`set_clipboard_text`, `popup_menu_at`)
   are `#[must_use]` `Answer`s: bind them with `let _ =`.
6. **Non-exhaustive structs** (`AccessibilityState`, `WindowAttributes`,
   `TitleBarOptions`, `KeyframeTiming`, `BoxShadow`, updater `Config`) cannot be
   written as literals from this crate: start from `Default::default()` and assign,
   or use a helper (`ui::with_duration`).
7. **The rail must keep its toggle reachable**: the flyout draws the same
   hamburger at its top, otherwise collapsing needs a click outside.
8. **A `canvas(..)` needs a size** from style or `on_layout`; without one it draws
   nothing. Keep the size in a signal and return an empty `Painter` below 1 px.
9. **The caption buttons sit on top of a hidden title bar**: pad the bar by
   `max(title_bar().right, 138) + 10`, not `title_bar().right`.
10. **A "selected row" pane is a fixed-height bar** (`ui::details_bar`, 56 px, fields
   in a horizontal `Scroll`). A wrapping card grows with its fields and eats the
   table; the page's table must keep its height.
11. **Anything taller than the window scrolls.** Settings wraps its cards in
   `scroll().test_id("settings-scroll")`; with a plain `flex_1` View the last card is
   clipped and unreachable.
12. **The rail's flyout keeps the rail's geometry**: 40 px header, 44 px rows, 2 px
   gaps, a 44 px icon column inset by 6, `top: 52` so it never covers the caption
   buttons, plus a transparent backdrop beside it whose `on_press` collapses the
   rail. Any other rhythm makes the icons jump when it opens.
13. **The framework owns keyed lists.** `list(count, row)` recycles cells and
   `at.index()` is reactive: never keep per-row state in a plain variable; build a
   `computed(move || RowItem(rows.get(at.index()).cloned()))` per cell and read it
   in bindings, and make each row's columns reactive with `each(columns, key, …)`.
   `key_at` supplies stable keys for reordering.
14. **Process icons come from `icon_rgba` as BGRA** (`GetDIBits`); `sys::icon` swaps
   to RGBA before PNG-encoding. Swapping the other way makes every icon red/blue.
15. **A null `PWSTR` is an access violation**: service descriptions and WTS
   strings are nullable — `rtm-core` guards with `is_null()`; keep it that way.
16. **CPU percentages**: `sysinfo::Process::cpu_usage()` is per-core; machine-wide
    is `cpu_usage() / cpu_count`. Never multiply by 100 again.
17. **Memory**: `Process::memory()` is the working set; Task Manager shows the
    *private* working set, read from `NtQuerySystemInformation` (entry offset +8).
18. **Only one thread may own the sampler.** `Sampler::new()` twice gives two CPU
    baselines and nonsense percentages.
19. **PS5.1 style YAML**: the CI workflow's PowerShell blocks stay plain ASCII.
20. **`nsh test` opens a phone-sized viewport** (390×844) unless the test says
    otherwise: pass `{ width: 1000, height: 700, platform: "windows" }` to
    `open()`, or every table clips and the heading looks missing. For a Rust app
    the entry is `open(".")`.
21. **`Sampler` is not `Send`**: build it inside the sampler thread, poll every
    100 ms until `procs` is non-empty, then settle on the settings interval — or
    the first frame shows an empty table.
22. **The app's `eprintln!` reaches `nsh test`'s output but not `nsh run`'s**, so a
    diagnostic print is a debugging tool for the headless loop only.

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

- `ui/locales/*.json` (nsh reads `locales/` beside `nsh.json`, Rust apps
  included), one file per language, keys are the **English source text**.
  `en.json` maps every key to itself, so English is a translation like the others.
- Placeholders are `%{0}`, `%{1}`… in the order the call site passes them; never
  write `{}` in a new key. `crate::i18n::tr(key)` looks a key up through
  `nsh_core::i18n::translate` (subscribes to locale and translations, so any text
  shown through it follows a language change), falls back to the key itself when
  the `<locale>.<key>` marker appears, then fills the placeholders. `tr_args(key,
  &[args])` fills `Failure` / status keys known only at run time.
- `t!` is not used: its named arguments cannot fill `%{0}` placeholders. Call
  `tr(...)` / `tr_args(...)` instead.
- Never call `tr()` at build time for text that must follow the language: pass
  `move || tr("…")` to `ui_text`, column definitions, page headings, settings
  labels/captions; rebuild only where structure changes (`dynamic`).
- The language is a setting (`Settings.language`, `None` = follow Windows) and
  applies through `i18n::apply_locale()` → `nsh_core::i18n::set_locale`.
- Windows' own status words (`Running`, `Established`, …) are keys too, so the
  `tr_status()` helper translates them without a table of its own.

## 8. Elevation and updates

- `sys::is_elevated()` is the token check; the ETW session and the
  `Diagnostics-Performance` query both need it.
- "Restart elevated" runs the exe through `ShellExecuteW("runas")` and quits the old
  instance 400 ms later, so one window is left.
- "Always start elevated" creates a scheduled task (`RTaskManagerElevated`,
  `ONLOGON`, `RL HIGHEST`) through `schtasks /Create`, itself run with `runas`:
  one UAC prompt per change. `sys::starts_elevated()` queries the task, and the
  Settings page re-reads it 1.5 s after a change.
- Deleting a service (services page context menu) needs an elevated token: the
  native `DeleteService` path is used when the app already runs elevated, and
  `elevate::run_elevated_wait` otherwise (an elevated `sc.exe stop & delete`
  through one UAC prompt). Before the service is removed, `reg.exe export`
  writes its `HKLM\SYSTEM\CurrentControlSet\Services\<name>` key to
  `<data dir>/services/<name>-<unix>.reg`; the recycle bin (`ui/src/recycle.rs`)
  puts it back or drops the file. The SCM ignores registry keys written behind
  its back until the next boot, so restoring *recreates* the service through
  `CreateService` (values read back from the export) and then re-imports the
  key for the parts that API cannot set (security descriptor, failure actions,
  `Parameters`). A non-elevated app starts itself as the elevated helper
  (`--restore-service`, see `rtaskmanager::service_helper`), which reports its
  failure back through a JSON result file. The list itself is persisted in
  Storage (`deletedServices`), and `sys::refresh_lists()` wakes the lists
  thread so the table updates without waiting for its 10 s tick.
- Updates run in `ui/src/updater.rs` with blocking `ureq` on worker threads
  (never JS `fetch`): the newest release's `latest.json` index
  (`https://github.com/sekzerd/RTaskManager/releases/latest/download/latest.json`)
  names the version, exe file, SHA-256 and size; releases published before the
  index existed fall back to the GitHub `releases/latest` API. The exe is
  downloaded, checked against the index digest, swapped in beside the running
  executable (`<stem>.old.exe` backup, cleaned on next start) and the app
  restarts. This works for both the standalone exe and the portable folder.
  Settings holds `autoUpdate` (default on: checks 10 s after start and every
  6 h, downloads and installs without asking), `proxy` (empty: the Windows
  WinINET system proxy from the registry) and `githubMirror` (optional prefix
  for GitHub download links such as `https://ghfast.top/`).
- Releasing: the tag workflow stamps the version into `ui/nsh.json`, then
  `nsh package ui --target windows` builds the app. The workflow copies
  `.nsh/out/RTaskManager/RTaskManager.exe` to `RTaskManager-v<version>.exe` and
  writes `latest.json` (version, file, SHA-256, size, url) beside it, publishing
  both uncompressed (the size profile in `.cargo/config.toml` keeps the exe
  small enough without UPX), alongside the legacy `RTaskManager-<version>.exe`
  name builds up to 0.3.3 look for. No zip, installer, `latest.yml` or signature
  is produced: update checks read the index and download only the standalone
  `RTaskManager-v<version>.exe`.

## 9. Commits

[Conventional Commits](https://www.conventionalcommits.org), English only:
`<type>(<scope>): <subject>` (imperative, lowercase, ≤ 50 chars), body wrapped at
72 explaining *why*. Scopes: `ui`, `pages`, `sys`, `core`, `types`, `docs`, `ci`.
One commit = one logical change; `git add <path>`, never `git add -A`; ask before
pushing, rebasing or deleting branches.

## 10. TODO

- The ETW IPv6/UDP event ids are grouped with IPv4/TCP by parity; verify the
  totals against `Get-NetTCPConnection` byte counters on a busy machine.
- The signature that `latest.json` carries has never been checked by a real
  release: publish one tagged build before trusting the updater.
- The About dialog links to the releases page; it does not self-update yet.
