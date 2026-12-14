# RTaskManager

[English](README.md) · [中文](README-zh.md)

A modern Windows 11–style Task Manager, built with **[Native Shell](https://nsh.dev)**
— the interface is TSX on nsh's native engine, the system access is Rust.

It shows what your PC is doing right now — every app and background process,
CPU / memory / disk / network / GPU use, startup entries, services, users and
connections — in one native window.

## What you get

- **Processes** — apps and background processes in separate sections, grouped per executable with `(N)` counts, efficiency-mode markers, memory/disk heat, real application icons and GPU usage; sortable columns, right-click menus and “End task”.
- **Performance** — CPU, memory, disk, network and GPU views with a live 60-second chart and a details card (cores, commit, pools, disk latency, adapter and driver).
- **App history** — CPU time, network and metered-network use per app for the last 24 hours / 7 days / 30 days, read from the same SRUM store Task Manager uses.
- **Startup apps** — what starts with Windows, who published it, and a switch to enable or disable each entry.
- **Services** — every Windows service with PID, description, group and start type, with start / stop / restart.
- **Users** — each session with its processes and aggregated CPU / memory / disk use; disconnect and sign-off, never against the session you are in.
- **Connections** — TCP / UDP endpoints with the owning process, local and remote addresses.
- **Details** — a wide, sortable table of every process (PID, status, user, CPU, memory, virtual memory, disk, GPU, threads, handles, start time).
- **Network per process** — received / sent throughput per process, from the kernel's ETW provider (needs administrator rights; the Settings page offers to restart elevated).
- **Settings** — theme, language (English, German, Spanish, French, Japanese, Korean, Chinese), start page and refresh rate, administrator rights with a single restart or an always-elevated logon task, and a self-updater that replaces the app with the next release.

A search box in the title bar filters every table, the hamburger opens the
labelled sidebar, and the rail keeps Settings one click away.

## Running it

Download the latest release and pick one:

- **Installer** — `RTaskManager-<version>-setup.exe`: per-user install (no administrator rights), Start-menu shortcut and in-place upgrades.
- **Portable** — `RTaskManager-<version>-windows-x86_64.zip`: unpack it anywhere and start `RTaskManager.exe`. Keep the `nsh` folder next to the executable; nsh does not build a single-file exe.

To build it yourself you need Windows 10/11 (x64), Rust stable and the
[nsh](https://nsh.dev/docs/installation) command line:

```powershell
nsh run ui                              # a window, hot reload while you edit
nsh package ui --target windows         # .nsh\out\RTaskManager\ + a .zip
```

## Status

Startup impact reads the boot log (`Diagnostics-Performance`) and per-process
network the kernel's ETW provider; both need administrator rights, and the
Settings page says so when the app runs standard. Releases are signed for the
built-in updater — publish one tagged build before relying on it.

Architecture, build details and the traps live in [AGENTS.md](AGENTS.md).
