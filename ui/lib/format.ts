// Number and time formatting, in the units Task Manager's columns use.

export function bytes(value: number): string {
  if (!value) return "0 MB";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let index = 0;
  let rest = value;
  while (rest >= 1024 && index < units.length - 1) {
    rest /= 1024;
    index += 1;
  }
  const digits = rest >= 100 ? 0 : rest >= 10 ? 1 : 1;
  return `${rest.toFixed(index === 0 ? 0 : digits)} ${units[index]}`;
}

/** A byte rate, as the Network columns show it. */
export function rate(value: number): string {
  if (!value) return "0 Mbps";
  const mbps = (value * 8) / 1_000_000;
  if (mbps < 1) return `${(value / 1024).toFixed(0)} Kbps`;
  return `${mbps.toFixed(1)} Mbps`;
}

export function percent(value: number, digits = 0): string {
  return `${value.toFixed(digits)}%`;
}

export function mhz(value: number): string {
  return value >= 1000 ? `${(value / 1000).toFixed(2)} GHz` : `${value} MHz`;
}

export function duration(seconds: number): string {
  if (!isFinite(seconds) || seconds <= 0) return "0:00:00";
  const total = Math.floor(seconds);
  const days = Math.floor(total / 86_400);
  const hours = Math.floor((total % 86_400) / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const clock = `${hours}:${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  return days > 0 ? `${days}d ${clock}` : clock;
}

/** Seconds of CPU time, as App history's column shows it. */
export function cpuTime(seconds: number): string {
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  if (hours > 0) return `${hours} h ${minutes} min`;
  if (minutes > 0) return `${minutes} min ${total % 60} s`;
  return `${total} s`;
}

export function startMoment(unix: number): string {
  if (!unix) return "";
  const date = new Date(unix * 1000);
  const month = date.getMonth() + 1;
  const day = date.getDate();
  const hours = String(date.getHours()).padStart(2, "0");
  const minutes = String(date.getMinutes()).padStart(2, "0");
  return `${month}/${day} ${hours}:${minutes}`;
}

/** A stable colour for a letter tile, so a group keeps its colour. */
export function tileColor(seed: string): string {
  const palette = [
    "#0F6CBD",
    "#8764B8",
    "#038387",
    "#C239B3",
    "#CA5010",
    "#498205",
    "#986F0B",
    "#986F0B",
  ];
  let hash = 0;
  for (let index = 0; index < seed.length; index += 1) {
    hash = (hash * 31 + seed.charCodeAt(index)) % 100_000;
  }
  return palette[hash % palette.length];
}

/** A cache level as CPUs describe it: `48 KB`, or `8 × 48 KB` for 8 caches. */
export function cacheSize(total: number, count: number): string {
  if (!total) return "—";
  const each = count > 0 ? total / count : total;
  return count > 1 ? `${count} × ${bytes(each)}` : bytes(each);
}
