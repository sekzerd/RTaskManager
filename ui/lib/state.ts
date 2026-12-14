// The one place the UI talks to Rust: the sampler's JSON, the list caches
// it refreshes on its own thread, and the actions every context menu runs.

import { signal } from "nsh";
import { Actions, Monitor } from "rtaskmanager-native";
import {
  type ActionResult,
  type AppEntry,
  type ConnInfo,
  type ServiceItem,
  type SessionInfo,
  type Snapshot,
  type StartupItem,
  EMPTY_SNAPSHOT as EMPTY,
} from "./types";

/** The sampler lives in Rust; one instance starts its threads. */
export const monitor = new Monitor();

export const snapshot = signal<Snapshot>(EMPTY);
export const services = signal<ServiceItem[]>([]);
export const startup = signal<StartupItem[]>([]);
export const connections = signal<ConnInfo[]>([]);
export const sessions = signal<SessionInfo[]>([]);
export const history = signal<AppEntry[]>([]);

/** Rolling 60-sample series for the Performance charts, oldest first. */
export const cpuSeries = signal<number[]>([]);
export const memSeries = signal<number[]>([]);
export const diskSeries = signal<number[]>([]);
export const netSeries = signal<number[]>([]);
export const gpuSeries = signal<number[]>([]);

function push(series: () => number[], value: number): number[] {
  const next = series().concat(value);
  return next.length > 60 ? next.slice(next.length - 60) : next;
}

/** `day` | `week` | `month`: the SRUM range the App history page shows. */
export const historyRange = signal("day");

/** What the title bar's search box filters the current table by. */
export const searchQuery = signal("");

/** The toast currently shown, empty when none. */
export const toastText = signal("");
export const toastKind = signal<"info" | "error">("info");
let toastTimer = 0;

export function toast(message: string, kind: "info" | "error" = "info") {
  toastText.set(message);
  toastKind.set(kind);
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toastText.set(""), 3200);
}

/** Fills `{}` placeholders, the same order the Rust side does. */
function fill(key: string, args: string[]): string {
  let out = key;
  for (const arg of args) {
    const at = out.indexOf("{}");
    if (at < 0) break;
    out = out.slice(0, at) + arg + out.slice(at + 2);
  }
  return out;
}

/** Runs an action and reports a failure as a toast; `true` when it worked. */
export function act(answer: string, okMessage?: string): boolean {
  let result: ActionResult;
  try {
    result = JSON.parse(answer) as ActionResult;
  } catch {
    toast(answer, "error");
    return false;
  }
  if (result.ok) {
    if (okMessage) toast(okMessage);
    return true;
  }
  toast(fill(result.key ?? "The action failed", result.args ?? []), "error");
  return false;
}

function parse<T>(raw: string, fallback: T): T {
  if (!raw) return fallback;
  try {
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

// One poll drives every page: the Rust thread samples once a second, and a
// page reads the signal it needs. JSON parsing of the list caches is cheap.
function poll() {
  const raw = monitor.snapshot;
  if (raw && raw !== "{}") {
    const next = parse<Snapshot>(raw, snapshot());
    snapshot.set(next);
    cpuSeries.set(push(cpuSeries, next.cpu_total));
    memSeries.set(
      push(memSeries, next.mem_total ? (next.mem_used / next.mem_total) * 100 : 0),
    );
    diskSeries.set(push(diskSeries, next.disk_active));
    netSeries.set(
      push(netSeries, (next.nets.reduce((sum, n) => sum + n.rx_rate + n.tx_rate, 0) * 8) / 1_000_000),
    );
    gpuSeries.set(push(gpuSeries, next.gpu_util));
  }
  services.set(parse<ServiceItem[]>(monitor.services, services()));
  startup.set(parse<StartupItem[]>(monitor.startup, startup()));
  connections.set(parse<ConnInfo[]>(monitor.connections, connections()));
  sessions.set(parse<SessionInfo[]>(monitor.sessions, sessions()));
  history.set(parse<AppEntry[]>(monitor.history, history()));
}

// The first poll runs at once, then often until the sampler's first snapshot
// arrives (its thread starts a few milliseconds after this module loads), and
// settles on the sampling interval after that.
poll();
let settle = setInterval(() => {
  poll();
  if (snapshot().procs.length > 0) {
    clearInterval(settle);
    setInterval(poll, 1000);
  }
}, 100);

/** Asks Rust for another SRUM range; the next poll picks it up. */
export function setHistoryRange(range: string) {
  historyRange.set(range);
  monitor.requestHistory(range);
}

/** Icons are decoded once per executable, in Rust, as PNG data URLs. */
const icons = new Map<string, string>();

export function exeIcon(exe: string): string {
  if (!exe) return "";
  const key = exe.toLowerCase();
  const hit = icons.get(key);
  if (hit !== undefined) return hit;
  const url = Actions.icon(exe);
  icons.set(key, url);
  return url;
}
