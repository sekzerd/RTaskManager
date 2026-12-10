# RTaskManager

[English](README.md) · [中文](README-zh.md)

A modern Windows 11–style Task Manager written in **Rust** with **GPUI Kit**.

It shows what your PC is doing right now — every app and background process, CPU / memory / disk / network usage, startup entries, services and connections — inside one native window with no runtime dependencies.

## What you get

- **Processes** — apps and background processes in separate sections, grouped per executable with `(N)` counts, efficiency-mode markers, colour-coded memory heat, real application icons, sortable columns and “End task”.
- **Performance** — CPU, memory, disk and network cards with live sparklines, a 60-second area chart and a statistics panel, plus a per-core utilisation grid.
- **Startup apps** — what starts with Windows, who published it, and a switch to enable or disable each entry.
- **Services** — all Windows services with PID, description and state, with start/stop controls.
- **Connections** — TCP / UDP endpoints with the owning process, local and remote addresses.
- **Details** — a wide, sortable table of every process (PID, status, user, CPU, memory, disk, threads, path).
- **Settings** — theme, refresh rate, default start page and font size, remembered between launches.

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

Application history and per-user views are not implemented yet, and per-process network usage shows `—`. Process, service, startup and connection data are live, and so is the whole performance page.

Architecture and contribution notes live in [AGENTS.md](AGENTS.md).
