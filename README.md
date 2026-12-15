# RTaskManager

[English](README.md) · [中文](README-zh.md)

A Windows 11–style Task Manager implemented entirely in Rust, with support for apps and background processes, CPU / memory / disk / network / GPU usage, startup apps, Windows services and network connections.

## Features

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

A search box in the title bar filters every table, the hamburger button opens the labelled sidebar, and Settings is always one click away on the rail.

## Running it

Download the latest version from the GitHub Release page:

- **Standalone** — `RTaskManager-v<version>.exe`, a single executable; no zip or installer.

## How to build

Requires Windows 10/11 (x64), Rust stable and [nsh](https://nsh.dev):

```powershell
# Install nsh
irm https://nsh.dev/install.ps1 | iex

# Check, test, run
nsh check ui
nsh test ui
nsh run ui

# Package a release (writes .nsh/out/RTaskManager/RTaskManager.exe)
nsh package ui --target windows
```

The release workflow copies `.nsh/out/RTaskManager/RTaskManager.exe` to `RTaskManager-v<version>.exe` and publishes it uncompressed. See [AGENTS.md](AGENTS.md) for more build details.
