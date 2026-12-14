// Performance: one resource at a time, the way Task Manager lays it out —
// the resource list down the left, the big number and its chart to the right.

import { Canvas, computed, signal, Text, View } from "nsh";
import type { CanvasRenderingContext2D } from "nsh";
import { Card, Field, GLYPH, Icon, PageHeading } from "../components";
import { bytes, duration, mhz, percent } from "../lib/format";
import {
  cpuSeries,
  diskSeries,
  gpuSeries,
  memSeries,
  netSeries,
  snapshot,
} from "../lib/state";
import { ui } from "../lib/theme";
import type { DiskInfo, NetInfo } from "../lib/types";
import { t, tr } from "../lib/i18n";

type Resource = "CPU" | "Memory" | "Disk" | "Network" | "GPU";

const RESOURCES: Resource[] = ["CPU", "Memory", "Disk", "Network", "GPU"];

const selected = signal<Resource>("CPU");

const GLYPHS: Record<Resource, string> = {
  CPU: GLYPH.cpu,
  Memory: GLYPH.memory,
  Disk: GLYPH.disk,
  Network: GLYPH.connections,
  GPU: GLYPH.display,
};

function current(resource: Resource) {
  const snap = snapshot();
  switch (resource) {
    case "CPU":
      return {
        value: snap.cpu_total,
        unit: "%",
        caption: `${snap.cpu_brand || t("CPU")} · ${snap.ncpus} × ${t("Logical processors")}`,
        max: 100,
      };
    case "Memory":
      return {
        value: snap.mem_total ? (snap.mem_used / snap.mem_total) * 100 : 0,
        unit: "%",
        caption: `${bytes(snap.mem_used)} / ${bytes(snap.mem_total)}`,
        max: 100,
      };
    case "Disk":
      return {
        value: snap.disk_active,
        unit: "%",
        caption: `${snap.disk_latency_ms.toFixed(1)} ms · ${t("Average response time")}`,
        max: 100,
      };
    case "Network":
      return {
        value: snap.nets.reduce((sum, net) => sum + net.rx_rate + net.tx_rate, 0) * 8 / 1_000_000,
        unit: "Mbps",
        caption: `${snap.nets.length} × ${t("Adapters")}`,
        max: Math.max(10, ...netSeries()) * 1.3,
      };
    default:
      return {
        value: snap.gpu_util,
        unit: "%",
        caption: snap.gpu_name || "GPU",
        max: 100,
      };
  }
}

function seriesOf(resource: Resource): () => number[] {
  switch (resource) {
    case "CPU":
      return cpuSeries;
    case "Memory":
      return memSeries;
    case "Disk":
      return diskSeries;
    case "Network":
      return netSeries;
    default:
      return gpuSeries;
  }
}

/** The area chart: grid lines and a filled series, drawn natively. */
function Chart(props: { series: () => number[]; max: number; color: string }) {
  const draw = (cx: CanvasRenderingContext2D) => {
    const width = cx.canvas.width;
    const height = cx.canvas.height;
    cx.clearRect(0, 0, width, height);
    const max = Math.max(1, props.max);
    cx.strokeStyle = ui().border;
    cx.lineWidth = 1;
    for (let row = 1; row < 4; row += 1) {
      const y = (height / 4) * row;
      cx.beginPath();
      cx.moveTo(0, y);
      cx.lineTo(width, y);
      cx.stroke();
    }
    const values = props.series();
    if (values.length < 2) return;
    const step = width / Math.max(1, values.length - 1);
    const point = (index: number) => {
      const value = Math.min(values[index], max);
      return { x: index * step, y: height - (value / max) * height };
    };
    cx.beginPath();
    cx.moveTo(0, height);
    for (let index = 0; index < values.length; index += 1) {
      const p = point(index);
      cx.lineTo(p.x, p.y);
    }
    cx.lineTo(width, height);
    cx.closePath();
    cx.globalAlpha = 0.28;
    cx.fillStyle = props.color;
    cx.fill();
    cx.globalAlpha = 1;
    cx.beginPath();
    for (let index = 0; index < values.length; index += 1) {
      const p = point(index);
      if (index === 0) cx.moveTo(p.x, p.y);
      else cx.lineTo(p.x, p.y);
    }
    cx.strokeStyle = props.color;
    cx.lineWidth = 2;
    cx.stroke();
  };
  return (
    <Canvas
      style={{ height: 200, width: "100%" }}
      draw={(cx) => draw(cx)}
    />
  );
}

function ResourceRow(props: { resource: Resource }) {
  const info = computed(() => current(props.resource));
  return (
    <View
      role="tab"
      accessibilityState={{ selected: selected() === props.resource }}
      onPress={() => selected.set(props.resource)}
      style={{
        height: 56,
        flexDirection: "row",
        alignItems: "center",
        gap: 10,
        paddingLeft: 10,
        paddingRight: 10,
        borderRadius: 5,
        backgroundColor:
          selected() === props.resource ? ui().selected : "transparent",
        borderLeftWidth: 3,
        borderColor:
          selected() === props.resource ? ui().railActive : "transparent",
      }}
      hoverStyle={{ backgroundColor: ui().hover }}
    >
      <Icon
        glyph={GLYPHS[props.resource]}
        size={16}
        color={selected() === props.resource ? ui().railActive : ui().muted}
      />
      <View style={{ flex: 1, gap: 1 }}>
        <Text style={{ fontSize: 13, color: ui().text }}>{props.resource}</Text>
        <Text style={{ fontSize: 11, color: ui().muted, numberOfLines: 1 }}>
          {percent(info().value, 1)}
        </Text>
      </View>
    </View>
  );
}

export function PerformancePage() {
  const info = computed(() => current(selected()));
  const snap = computed(() => snapshot());
  const color = computed(() =>
    selected() === "CPU"
      ? ui().accent
      : selected() === "Memory"
        ? "#8764B8"
        : selected() === "Disk"
          ? "#038387"
          : selected() === "Network"
            ? "#C239B3"
            : "#CA5010",
  );
  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading title={t("Performance")} subtitle={selected()} />
      <View style={{ flex: 1, flexDirection: "row", paddingLeft: 20, paddingRight: 20, paddingBottom: 16, gap: 16 }}>
        <View
          style={{
            width: 200,
            borderWidth: 1,
            borderColor: ui().border,
            borderRadius: 8,
            padding: 6,
            gap: 2,
            backgroundColor: ui().page,
          }}
        >
          {RESOURCES.map((item) => (
            <ResourceRow resource={item} />
          ))}
        </View>
        <View style={{ flex: 1, gap: 14 }}>
          <View style={{ flexDirection: "row", alignItems: "flex-end", gap: 10 }}>
            <Text style={{ fontSize: 34, fontWeight: "600", color: ui().text }}>
              {selected() === "Network"
                ? `${info().value.toFixed(1)}`
                : `${info().value.toFixed(0)}`}
            </Text>
            <Text style={{ fontSize: 14, color: ui().muted, paddingBottom: 6 }}>
              {info().unit}
            </Text>
            <View style={{ flex: 1 }} />
            <Text style={{ fontSize: 12, color: ui().muted, paddingBottom: 8, numberOfLines: 1 }}>
              {info().caption}
            </Text>
          </View>
          <View
            style={{
              borderWidth: 1,
              borderColor: ui().border,
              borderRadius: 8,
              padding: 12,
              gap: 8,
            }}
          >
            <Text style={{ fontSize: 13, fontWeight: "600", color: ui().text }}>
              {`${tr(selected())} ${t("Utilization")}`}
            </Text>
            <Chart series={seriesOf(selected())} max={info().max} color={color()} />
            <Text style={{ fontSize: 11, color: ui().muted }}>
              {tr("%{0} utilization % (60s)", tr(selected()))}
            </Text>
          </View>
          <Card title={tr("%{0} details", tr(selected()))}>
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 16 }}>
              {selected() === "CPU" ? (
                <>
                  <Field label={t("Cores")} value={String(snap().physical_cores || snap().ncpus)} />
                  <Field label={t("Logical processors")} value={String(snap().ncpus)} />
                  <Field label={t("Speed")} value={mhz(snap().cpu_freq_mhz)} />
                  <Field label={t("Processes")} value={String(snap().procs.length)} />
                  <Field label={t("Threads")} value={String(snap().thread_count)} />
                  <Field label={t("Handles")} value={String(snap().handles_total)} />
                  <Field label={t("Uptime")} value={duration(snap().uptime)} />
                  <Field label={t("Host")} value={snap().host_name} />
                </>
              ) : null}
              {selected() === "Memory" ? (
                <>
                  <Field label={t("In use")} value={bytes(snap().mem_used)} />
                  <Field label={t("Available")} value={bytes(snap().mem_available)} />
                  <Field label={t("Committed")} value={`${bytes(snap().commit)} / ${bytes(snap().commit_limit)}`} />
                  <Field label={t("Cached")} value={bytes(snap().cache_bytes)} />
                  <Field label={t("Paged pool")} value={bytes(snap().pool_paged)} />
                  <Field label={t("Non-paged pool")} value={bytes(snap().pool_nonpaged)} />
                </>
              ) : null}
              {selected() === "Disk" ? (
                <>
                  {snap().disks.map((disk: DiskInfo) => (
                    <Field
                      label={disk.name || disk.mount}
                      value={`${bytes(disk.total - disk.available)} / ${bytes(disk.total)}`}
                    />
                  ))}
                  <Field label={t("Active time")} value={percent(snap().disk_active, 1)} />
                  <Field label={t("Average response time")} value={`${snap().disk_latency_ms.toFixed(1)} ms`} />
                </>
              ) : null}
              {selected() === "Network" ? (
                <>
                  {snap().nets.map((net: NetInfo) => (
                    <Field
                      label={net.name}
                      value={`↓ ${(net.rx_rate / 1024).toFixed(0)} KB/s · ↑ ${(net.tx_rate / 1024).toFixed(0)} KB/s`}
                    />
                  ))}
                  <Field label={t("Adapters")} value={String(snap().nets.length)} />
                </>
              ) : null}
              {selected() === "GPU" ? (
                <>
                  <Field label={t("Adapter")} value={snap().gpu_name || "—"} />
                  <Field label={t("Driver version")} value={snap().gpu_driver || "—"} />
                  <Field label={t("Dedicated GPU memory")} value={bytes(snap().gpu_memory)} />
                  <Field label={t("In use")} value={bytes(snap().gpu_dedicated_used)} />
                  <Field label={t("Shared GPU memory")} value={bytes(snap().gpu_shared_used)} />
                </>
              ) : null}
            </View>
          </Card>
        </View>
      </View>
    </View>
  );
}
