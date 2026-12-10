# RTaskManager

[English](README.md) · [中文](README-zh.md)

A modern Windows 11–style Task Manager written in **Rust** with **GPUI Kit**.

It shows what your PC is doing right now — every app and background process, CPU / memory / disk / network usage, startup entries, services and connections — inside one native window with no runtime dependencies.

## What you get

- **Processes** — apps and background processes in separate sections, grouped per executable with `(N)` counts, efficiency-mode markers, colour-coded memory/disk heat, real application icons, GPU usage, sortable columns and “End task”.
- **Performance** — CPU, memory, disk, GPU and network cards with live sparklines, a 60-second area chart and a statistics panel (handles, pools, commit, disk latency), plus “Open Resource Monitor”.
- **App history** — cumulative CPU time, network and metered-network use per app over the last 24 hours / 7 days / 30 days, read from the same SRUM store Windows Task Manager uses.
- **Startup apps** — what starts with Windows, who published it, and a switch to enable or disable each entry.
- **Services** — all Windows services with PID, description, group and start type, with start/stop controls.
- **Users** — every interactive logon session with its processes and aggregated CPU / memory / disk use.
- **Connections** — TCP / UDP endpoints with the owning process, local and remote addresses.
- **Details** — a wide, sortable table of every process (PID, status, user, CPU, memory, disk, GPU, threads, handles, command line).
- **Settings** — language, light/dark theme, interface font and weight, font size, Mica / Mica Alt / blurred / solid backdrop, refresh rate and default start page, remembered between launches.

Extra conveniences: a hamburger button that opens a labelled sidebar, a centred search box in the title bar, “Run new task”, a pause button, light/dark themes, and shortcuts (`F5` refresh, `Ctrl+F` search, `Alt+N` new task).

## Running it

Download `RTaskManager-vX.Y.Z.exe` from the latest GitHub Release and double-click it — no installer, no runtime required.

To build it yourself, you need Windows 10/11 (x64) and Rust stable (1.85+):

```powershell
cargo build --release
.\target\release\rtaskmanager.exe
```

A packaged build is produced automatically for every `v*` tag (see `.github/workflows/release.yml`).

## Status

Application history, per-user views and GPU usage are live. Per-process network usage and the startup-impact rating still show placeholders.

Architecture and contribution notes live in [AGENTS.md](AGENTS.md).
