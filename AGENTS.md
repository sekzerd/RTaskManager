# AGENTS.md — RTaskManager developer guide

For anyone (human or AI) picking this project up: this file records **how to build it, how the UI is structured, which traps already cost hours, how to verify a change, and how to commit**. Read sections 3 and 4 before touching code.

## 1. What this project is

a Rust + [GPUI Kit](https://gpui-kit.com/) 0.13 desktop app that reproduces the UI and data, a Windows 11–style Task Manager.

- Dependencies: `gpui-kit` (gpui / gpui-base / gpui-component / bundled icons), `sysinfo` 0.40, `windows` 0.62, `image` 0.25, `serde`, `winreg`.
- Data flow: a background `Sampler` thread (sysinfo + Win32 + PDH) → `mpsc` → the UI polls every 180 ms → `Snapshot` → page delegates / row lists. App history is queried from SRUM on its own thread; Users data comes from WTS sessions.

## 2. Build and run

```bash
# Local builds keep an UNTRACKED .cargo/config.toml that pins rustc to this
# machine's stable toolchain (the rustup shim otherwise resolves an old 1.83
# and fails with "compiled by an incompatible version of rustc"). The file is
# gitignored on purpose: CI must use its own toolchain, and a committed pin
# with a local path breaks every GitHub Actions run.
cargo build

# Run a specific page / open the sidebar, useful for per-page screenshot checks
RTM_PAGE=performance ./target/debug/rtaskmanager.exe
RTM_RAIL=1 ./target/debug/rtaskmanager.exe
```

- Pages accepted by `RTM_PAGE`: `processes`, `performance`, `apphistory`, `startup`, `services`, `users`, `connections`, `details`, `settings`.

- `failed to remove target\debug\rtaskmanager.exe` means the app is still running: `taskkill /F /IM rtaskmanager.exe`, then rebuild.
- After any UI change, build **and** take a screenshot (section 6).

## 3. UI structure

```
src/
├─ app.rs           Page enum, TaskManager state, sampler loop, every action
├─ shell/           window chrome: titlebar.rs, rail.rs, dialogs.rs (toast/run/about)
├─ ui.rs            page_heading, page_subtitle, list_header, row_bg, row_hover
├─ theme.rs         FONTS, apply_shell_theme, apply_backdrop, zoomed_window_size
├─ pages/           one file per page; processes/ splits its model, delegate and page;
│                   list.rs holds the kit the hand-drawn list pages share
├─ win/             one module per Windows domain, re-exported from win/mod.rs
└─ sampler.rs, pdh.rs, srum.rs, i18n.rs, settings.rs, tray.rs, format.rs, z.rs
```

`TaskManager`'s `impl` blocks are spread over the modules that own the behaviour
(rail and title bar in `shell/`, each page's render + actions in `pages/`); only
`Render` and the state live in `app.rs`.

```
root (relative, bg = background)
├─ titlebar (52px, custom-drawn, on_mouse_down → start_window_move)
│   ├─ left:  app icon + tr("Task Manager")
│   ├─ centre: search box, absolutely positioned (left_0/right_0, centred)
│   └─ right: minimised/maximised/close as plain divs + on_mouse_down, absolute right_0
├─ body (relative, min_w_0, overflow_hidden)
│   ├─ rail (64px, icons only; active item = blue icon + 3px blue bar)
│   ├─ page (flex_1, min_w_0, min_h_0, overflow_hidden)
│   └─ rail_overlay()   ← 300px overlay when rail_expanded (180ms eased width+opacity)
└─ overlays: toast / run-new-task / about
```

The shell mirrors Windows 11 Task Manager: 52px title bar with a hairline bottom border, a 52px icon rail, white content area on a `#F3F3F3` shell, window default 920×700. The title bar carries a gradient app mark, the centred search field (magnifier + bordered white pill) and the three window buttons. The rail draws a 34px rounded pill per item, a 3px blue indicator on the active row, and a hairline above the pinned Settings entry. The Processes page draws a 56px heading row (title + run/end/efficiency toolbar) then a `DataTable` (`with_size(28)`, `header_row_height(52)`); other pages draw rows themselves and share `list_header()`. Every table's header band is the same one style: the `table_head` tint, a `table_row_border` hairline and 12px `pages::list::header_label()` labels (muted, semibold + solid while that column sorts) — the Details `DataTable` gets it through `DetailTable::render_th`, the five hand-drawn lists through `list_header()`. Every page starts with `ui::page_heading()` — the same 56px band, 20px left inset and 22px semibold title the Processes page shows — plus an optional `ui::page_subtitle()`, so the title never shifts when switching pages; Performance, App history, Startup, Services, Users, Connections and Details all use it. The Details table is striped (`DataTable::stripe(true)`) and the hand-drawn lists use `pages/list.rs` (`list_page`, `list_row`, `cell`, `name_cell`, `menu_item`) on top of `ui::row_bg` / `ui::row_hover`; the Processes table follows Task Manager instead (plain white rows, no separators, blue heat-washed resource cells, recessed section bands for Apps / Background). Startup, Services, Users, Connections and App history are full-width framed tables: `list_page` draws one bordered, rounded surface with the header band capped into its top edge and a `table_row_border` hairline under it — the same frame `DataTable` gives the Details table (actions in row context menus); Processes and Details show a detail card under the table for the selected row. Every card in the app comes from `pages/card.rs`: `card_shell` (10px radius, `tokens.table` fill, a `border.opacity(0.75)` hairline and `shadow_sm`), `card_frame` (the same surface with `p_4`/`gap_3`) for the detail cards, `card_caption` + `card_divider` for a card's own labels and internal hairlines, and two grids — `field_grid` (11px muted label over a 13px value, equal columns that wrap) and `stat_grid`/`stat_tile` (same geometry, a 15px semibold number on a tinted tile). The Performance chart card, its statistics and the Settings groups all draw from that kit instead of declaring their own surface. A process row's right-click menu mirrors Windows 11 (expand/collapse, end task, efficiency mode, always on top, create dump file, go to details, go to services, open file location, search online, copy, properties) and selects the row before it opens; `win::create_dump` writes `<name> (<pid>).DMP` to `%TEMP%` on the background executor, `win::set_window_topmost` pins the process's own main window, and `go_to_service` jumps to the Services page when the PID hosts a service. The Details table carries the Details-tab menu instead: end task, end process tree (a `ConfirmDialog`, `win::terminate_process_tree` ends the descendants children-first and never this process), a `Resource values` submenu that shows or hides the CPU/Memory/Disk/Network/GPU columns (`DetailTable::set_resource_visible` + `TableState::refresh`), efficiency mode, always on top (disabled when the process has no window), create dump file, go to services, open file location, search online, copy (the whole row as tab-separated text) and properties; like the Processes rows it selects the row on right-click, so the card and toolbar follow the menu. Rail order: Processes, Performance, App history, Startup apps, Services, Users, Connections, Details; Settings sits at the bottom. Settings groups its rows into Appearance / Behavior / System cards (`setting_section`); every control sits in a fixed 232px right-hand column, dropdowns are `Size::Medium` (32px) and the font-size stepper is 36px tall so rows stay comfortable mouse targets. The Performance page uses a 308px card rail with sparkline tiles and a 4-column stat grid. Zoom 50–200 % comes from `z.rs` (`zp()`), settings persist in `AppSettings { zoom, animations }`, and animations gate the rail flyout, page fade and toast. The App history / Startup / Services / Users / Connections pages have no side panel: actions live in row context menus (`ContextMenuExt` + `PopupMenu`).

## 4. Traps you must know

1. **Toolchain**: `.cargo/config.toml` pins `rustc` to the stable rustup toolchain. Without it the rustup cargo resolves an old 1.83 shim and every dep fails with `compiled by an incompatible version of rustc`; if `target/` already holds 1.83 artifacts, `cargo clean` once.
2. **Icons**: `gpui_kit::assets::IconName` is the full Lucide catalog, but the `Assets` source only embeds `default-icons.txt`. Use `application().with_assets(assets::AllAssets)` — with `assets::Assets`, newer names (`Users`, `Activity`, `Server`, `List`, `Pin`, `Wifi`) render **silently blank**.
3. **`theme.accent` is a pale hover tint, not a brand colour.** Use `theme.blue` for emphasis, white on top of it, and `theme.foreground.opacity(0.65)` for inactive icons.
4. **A plain `div()` needs `.id(..)` to be hit-testable**; without an id, `on_mouse_down` / `hover` never fire (rail items, hamburger, overlay rows).
5. **Missing window buttons on the right = horizontal page overflow.** Add `min_w_0().overflow_hidden()` to the body and every page root; do not go chasing icons.
6. **Icon colours**: `GetDIBits` returns **BGRA**, and `gpui::RenderImage` reads BGRA as well — do not `swap(0,2)` or red/blue end up exchanged.
7. **CPU percentages**: `sysinfo::Process::cpu_usage()` is per-core; machine-wide is `cpu_usage() / cpu_count`. Do not multiply by 100 again.
8. **Memory metric**: `Process::memory()` is the working set (includes shared pages); KTM shows the _private_ working set. `process_extras()` reads `WorkingSetPrivateSize`, `HandleCount` and `SessionId` from one `NtQuerySystemInformation(SystemProcessInformation)` sweep (private WS is at entry offset +8, inside the binding's `Reserved1`).
9. **Thread counts**: `Process::tasks()` is always `None` on Windows — use a `TH32CS_SNAPTHREAD` snapshot.
10. **Seed `PWSTR` reads**: service config pointers (`lpDescription`, `lpLoadOrderGroup`) and WTS strings can be **null**. Calling `.to_string()` on a null `PWSTR` is an access violation at startup; guard with `is_null()` (`pwstr_to_string`).
11. **Table delegates**: data lives on `TableState::delegate()` / `delegate_mut()`, not on `TableState`. Row clicks arrive as `TableEvent::SelectRow`.
12. **`when()`** needs `use gpui_kit::prelude::FluentBuilder as _;`; use `.font_weight(FontWeight::SEMIBOLD)` (there is no `font_semibold()`).
13. **Scroll containers** need `.id("x").overflow_y_scroll()`; a bare `Div` has no scroll method.
14. **Column widths must sum to the content width.** Fixed-width rows and `DataTable` columns do not shrink; a sum wider than the page pushes the rightmost column (and the window buttons) out of view. Check every header/row pair after widening a column. The 920×700 default leaves 872 logical px of content; the Processes columns (260/108/76/72/76/76/76/100) fit with room to spare.
15. **`h_flex()` centres its children vertically.** A page wrapped as `h_flex().child(table_column).child(side_panel)` vertically centres the column: the heading, the header row and the first rows vanish and the list looks scrolled mid-way. Add `.items_stretch()` to the wrapper. `v_flex()` does not do this.
16. **Screenshots on a scaled display need a DPI-aware capture process.** At 125 % a DPI-unaware script gets virtualised `GetWindowRect` values and `PrintWindow` then renders only the left ~80 % of the window: titlebar buttons and the rightmost columns look missing. Call `SetProcessDpiAwareness(2)` before `GetWindowRect`/`PrintWindow` and check that the bitmap is physical size (920×700 logical → 1168×884 here at 125%).
17. **`Theme::change` resets every palette it touches.** The light shell colours (`background` #F3F3F3, `border` #E3E3E3) and the font family/size must be re-applied *after* each theme switch via `apply_shell_theme`. Setting them only in `TaskManager::new` leaves dark mode with light chrome and white-on-white rail icons and title text. Only override the colours in light mode — the dark defaults are already correct.
18. **The Processes heat tint is theme-aware.** `heat_tint(t, dark)` ramps #D6F1FF→#79CFFF in light mode and navy→saturated blue in dark mode; pass `cx.theme().is_dark()` from `render_td`. A single light ramp makes dark-mode cells near-white with unreadable row text.
19. **`TableState::set_selected_row` emits `TableEvent::SelectRow`.** On the Processes page that event is routed to `handle_proc_row_click`, where a section or group row toggles its expansion. Selecting from a context menu must wrap the call in `selecting_for_menu`, or right-clicking a group expands it.
20. **A context menu needs an owning entity.** `TableDelegate` has no `App`, so the row menu snapshots a `MenuTarget` at render time and dispatches through `RowAction` on the `TaskManager` (`proc_menu_action`); never hold a live borrow of the delegate across the menu's lifetime, the table rebuilds every sample.
21. **`PrintWindow` orientation is not fixed across builds.** This gpui/DComp build returns rows top-down (the blue logo lands in the top-left corner); an older capture in this repo needed flipped rows. Before trusting a screenshot, assert the blue logo pixel mass in the top-left vs bottom-left; never assume the flip direction.

## 5. Data and grouping semantics

- `Snapshot` (sampler.rs): per-process rows (pid / parent / name / exe / cmd / user / status / cpu / mem / virt / disk_read / disk_write / start / run / threads / handles / session_id / gpu / has_window / efficiency) plus machine-wide CPU, memory, disk activity/latency, network, GPU, memory pools and uptime.
- Grouping: aggregate by **full executable path**; `count > 1` becomes an expandable group row, otherwise a single row.
- `Apps / Background` split: `has_window` (owns a visible, titled, non-tool, non-cloaked top-level window) and the process is not a host (`conhost` / `OpenConsole` / `csrss` / `dwm` / `RuntimeBroker` / `SearchHost` / …).
- The `(N)` in a section header counts **groups**, not processes.
- Memory heat: blue wash that deepens with the value relative to the largest visible row; below 4% no tint.
- GPU: `pdh.rs` opens one PDH query for `GPU Engine(*)\\Utilization Percentage` (values are per engine; sum per `pid_N_...` instance and clamp to 100), `GPU Adapter Memory` (dedicated/shared) and `PhysicalDisk(_Total)` disk time/latency. Adapter name, driver version and dedicated total come from the display class registry key.
- App history: `srum.rs` dynamically loads `srumapi.dll` (`SruQueryStatsEx`), calls `CoInitializeEx` first, queries CPU provider 1 (columns 0/1 = foreground/background cycle time, 100 ns units) and network provider 0 (columns 3/4 = sent/received bytes, column 5 = profile flags; bit 0 = metered). It aggregates per executable and converts NT device paths with `nt_path_to_win`.
- Users: `win::list_sessions()` uses WTS (`WTSEnumerateSessionsW` + `WTSQuerySessionInformationW`); the page groups interactive-session processes by user name and aggregates CPU/memory/disk.

## 5b. Desktop integration (settings.rs, tray.rs, win/)

- **Settings dropdowns**: `pages/settings.rs` defines `Choice` + `build_select`.
  Each choice's `title()` goes through `i18n::tr` at paint time, so the six
  `SelectState` entities on `TaskManager` relabel on a language change instead of
  being rebuilt. Add a new choice list next to the existing ones and a `Setting`
  variant for the setter.
- **Tray**: `tray.rs` runs a hidden Win32 window on its own thread (GPUI has no tray
  API). Closing the app window is intercepted with `window.on_window_should_close`
  and hides it while `tray::is_enabled()`; the menu's Show posts `WM_APP + 2`.
  The helper window carries the same title as the app, so `main_window()` skips
  class `RTaskManagerTray` when looking for the real window.
- **Task Manager replacement**: `win::task_manager_replaced` /
  `set_task_manager_replaced` write `Debugger` under the `taskmgr.exe` IFEO key.
  HKLM needs an elevated process; the plain build shows the error toast.
- **Updates**: the About dialog compares `CARGO_PKG_VERSION` with the `version:`
  line of `latest.yml` fetched from
  `https://github.com/sekzerd/RTaskManager/releases/latest/download/latest.yml`
  (curl.exe, no TLS dependency). The release workflow writes that manifest next to
  the exe, so a tagged release is all the feed needs.

## 6. Internationalisation (i18n.rs + locales/)

The UI is translated at runtime; nothing in `src/` may contain non-English text.

- **Key = English source text.** `i18n::tr("Processes")` returns `"进程"` / `"Prozesse"` / … and the key itself for English. `tr_args("Ended {}", &[&name])` fills `{}` placeholders in order (the same number of `{}` must survive translation).
- **Tables** are flat JSON objects (`key -> translation`, plus `_native_name`) in `locales/`: `zh-CN`, `zh-TW`, `ja`, `ko`, `fr`, `de`, `es`. They are embedded with `include_str!` and parsed on first use; `System` follows `GetUserDefaultUILanguage()`.
- **Dynamic labels** (process/service/TCP states produced by `win/` and `sampler.rs`) are English keys too; translate them where they are rendered with `i18n::tr_owned(&state)`.
- **Table column names are built once**, so `localize_tables()` in `render()` rebuilds them when the language changes; long-lived widgets (input placeholders, cached labels like `start_page_label`) must be refreshed in `TaskManager::set_language`.
- **Adding a string**: write `tr("English text")` at the call site, then add the key to all seven locale files. `cargo test` fails (`every_key_used_in_the_sources_is_translated`) when a call-site key is missing from a table, when tables have different key sets, when a translation is empty, or when placeholder counts differ.
- `sources_contain_no_cjk` fails if any `src/**/*.rs` file carries CJK, kana, hangul or fullwidth text — put such text in `locales/` only.

## 7. Verification loop (mandatory for UI work)

1. Launch the page: `RTM_PAGE=processes|performance|apphistory|startup|services|users|connections|details|settings`.
2. Screenshot with `PrintWindow(hwnd, hdc, 2)`, selecting the window by **process id**, not title: the Hermes desktop window can also be titled `RTaskManager`. `ImageGrab` + `SetForegroundWindow` is unreliable when another app holds the foreground lock and silently captures the wrong window.
3. Compare row height, column widths, header structure, section bands and empty states against the reference capture.
4. To capture the reference app: KTaskManager runs at **high integrity**, so UIPI blocks injected mouse/keyboard — do not script clicks. Start it with `--smoke-pages` (it walks every page itself) and grab frames with `PrintWindow(hwnd, hdc, 2)`.

## 8. Commits

[Conventional Commits](https://www.conventionalcommits.org), English only:

```
<type>(<scope>): <subject>

<body>

<footer>
```

- **type**: `feat` `fix` `docs` `style` `refactor` `perf` `test` `build` `ci` `chore` `revert`; **scope** = module, lowercase (`ui`, `sampler`, `srum`, `i18n`, `win`, `pdh`).
- **subject**: imperative, lowercase, ≤50 chars, no trailing period. **body**: wrap at 72, explain *why*, not the diff. **footer**: `Closes #123`, `Co-authored-by: Name <email>`.
- Breaking change: `!` after type/scope plus a `BREAKING CHANGE:` footer.
- One commit = one logical change. Never mix formatting, renames or dep bumps with behavior changes.
- Before committing: `git status` → `git add <path>` (never `git add -A`) → review `git diff --staged`. No secrets, no `target/`, no files >10 MB. Never `--no-verify`.
- Ask before `push`, `reset --hard`, `rebase` or deleting branches.

## 9. TODO

- Per-process network (ETW) — the Network column is currently a dash; file/disk and GPU are real.
- Startup impact: Windows keeps the measured value in a private boot-performance store; the Startup page shows name/publisher/state/location only.
- App history "Delete usage history": `SruDeleteStatsByAppName` exists but its signature is undocumented; do not call it blind.
- Multiple GPU adapters: the Performance GPU tab aggregates the first (discrete) adapter; GPU 1 / per-engine views are not split out yet.
- Align Chromium/Edge group memory accounting with KTM.
- Release packaging lives in `.github/workflows/release.yml` (`v*` tag → `RTaskManager-<tag>.exe`, `.zip` and the `latest.yml` update manifest the About dialog reads).
