# AGENTS.md — RTaskManager developer guide

For anyone (human or AI) picking this project up: this file records **how to build it, how the UI is structured, which traps already cost hours, and how to verify a change**. Read sections 3 and 4 before touching code.

## 1. What this project is

a Rust + [GPUI Kit](https://gpui-kit.com/) 0.13 desktop app that reproduces the UI and data, a Windows 11–style Task Manager.

- Dependencies: `gpui-kit` (gpui / gpui-base / gpui-component / bundled icons), `sysinfo` 0.40, `windows` 0.62, `image` 0.25, `serde`, `winreg`.
- Data flow: a background `Sampler` thread (sysinfo + Win32) → `mpsc` → the UI polls every 180 ms → `Snapshot` → page delegates / row lists.

## 2. Build and run

```bash
# Use the rustup cargo (the cargo on PATH here is a third-party build that can produce broken artifacts)
cargo build

# Run a specific page / open the sidebar, useful for per-page screenshot checks
RTM_PAGE=performance ./target/debug/rtaskmanager.exe
RTM_RAIL=1 ./target/debug/rtaskmanager.exe
```

- `failed to remove target\debug\rtaskmanager.exe` means the app is still running: `taskkill /F /IM rtaskmanager.exe`, then rebuild.
- After any UI change, build **and** take a screenshot (section 6).

## 3. UI structure (app.rs)

```
root (relative, bg = background)
├─ titlebar (52px, custom-drawn, on_mouse_down → start_window_move)
│   ├─ left:  app icon + “任务管理器”
│   ├─ centre: search box, absolutely positioned (left_0/right_0, centred)
│   └─ right: minimised/maximised/close as plain divs + on_mouse_down, absolute right_0
├─ body (relative, min_w_0, overflow_hidden)
│   ├─ rail (64px, icons only; active item = blue icon + 3px blue bar)
│   ├─ page (flex_1, min_w_0, min_h_0, overflow_hidden)
│   └─ rail_overlay()   ← 300px overlay when rail_expanded (180ms eased width+opacity)
└─ overlays: toast / run-new-task / about
```

Pages draw no page title; they lay a table straight into the content area. The process page uses `DataTable` (`with_size(44)`, `header_row_height(64)`); other pages draw rows themselves and share `list_header()`.

## 4. Traps you must know

1. **Toolchain**: build with the rustup `cargo.exe` only. The third-party cargo can leave `target/` empty and later fail with `compiled by an incompatible version of rustc`.
2. **Icon names**: use `gpui_kit::assets::IconName` (full Lucide catalog). `component::IconName` only carries the default bundle and renders **silently blank** for missing names. Check `gpui-kit-assets-*/default-icons.txt`; `LayoutGrid / Activity / Rocket / Server / List / X / Pin / Wifi` are not in the default bundle.
3. **`theme.accent` is a pale hover tint, not a brand colour.** Use `theme.blue` for emphasis, white on top of it, and `theme.foreground.opacity(0.65)` for inactive icons.
4. **A plain `div()` needs `.id(..)` to be hit-testable**; without an id, `on_mouse_down` / `hover` never fire (rail items, hamburger, overlay rows).
5. **Missing window buttons on the right = horizontal page overflow.** Add `min_w_0().overflow_hidden()` to the body and every page root; do not go chasing icons.
6. **Icon colours**: `GetDIBits` returns **BGRA**, and `gpui::RenderImage` reads BGRA as well — do not `swap(0,2)` or red/blue end up exchanged.
7. **CPU percentages**: `sysinfo::Process::cpu_usage()` is per-core; machine-wide is `cpu_usage() / cpu_count`. Do not multiply by 100 again.
8. **Memory metric**: `Process::memory()` is the working set (includes shared pages); KTM shows the _private_ working set. This project reads `WorkingSetPrivateSize` from `NtQuerySystemInformation(SystemProcessInformation)` (the windows binding hides it inside `Reserved1`, i.e. entry offset +8).
9. **Thread counts**: `Process::tasks()` is always `None` on Windows — use a `TH32CS_SNAPTHREAD` snapshot.
10. **Table delegates**: data lives on `TableState::delegate()` / `delegate_mut()`, not on `TableState`. Row clicks arrive as `TableEvent::SelectRow`.
11. **`when()`** needs `use gpui_kit::prelude::FluentBuilder as _;`; use `.font_weight(FontWeight::SEMIBOLD)` (there is no `font_semibold()`).
12. **Scroll containers** need `.id("x").overflow_y_scroll()`; a bare `Div` has no scroll method.

## 5. Data and grouping semantics

- `Snapshot` (sampler.rs): per-process rows (pid / parent / name / exe / cmd / user / status / cpu / mem / virt / disk_read / disk_write / start / run / threads / has_window / efficiency) plus machine-wide CPU, memory, disk, network and uptime.
- Grouping: aggregate by **full executable path**; `count > 1` becomes an expandable group row, otherwise a single row.
- `Apps / Background` split: `has_window` (owns a visible, titled, non-tool, non-cloaked top-level window) and the process is not a host (`conhost` / `OpenConsole` / `csrss` / `dwm` / `RuntimeBroker` / `SearchHost` / …).
- The `(N)` in a section header counts **groups**, not processes.
- Memory heat: blue wash that deepens with the value relative to the largest visible row; below 4% no tint.

## 6. Verification loop (mandatory for UI work)

1. Launch the page: `RTM_PAGE=processes|performance|startup|services|connections|details|settings`.
2. Screenshot with the external helper: `grabshot.py "RTaskManager" out.png` (SetForeground + ImageGrab) or `PrintWindow(hwnd, hdc, 2)`.
3. Compare row height, column widths, header structure, section bands and empty states against the reference capture.
4. To capture the reference app: KTaskManager runs at **high integrity**, so UIPI blocks injected mouse/keyboard — do not script clicks. Start it with `--smoke-pages` (it walks every page itself) and grab frames with `PrintWindow(hwnd, hdc, 2)`.

## 7. TODO

- Application history (SRUM `SruQueryStats`) and Users (WTS sessions) pages.
- Per-process network (ETW) and GPU utilisation.
- Align Chromium/Edge group memory accounting with KTM.
- Settings rows for language / UI font / backdrop are visual placeholders only.
- Release packaging lives in `.github/workflows/release.yml` (`v*` tag → `RTaskManager-<tag>.exe`).
