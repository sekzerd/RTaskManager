// Performance: one resource at a time, the way Task Manager lays it out —
// the resource list down the left, the big number and its chart to the right.

import { Canvas, computed, Scroll, signal, Text, View } from "nsh";
import type { CanvasRenderingContext2D } from "nsh";
import { Actions } from "rtaskmanager-native";
import { Bar, Card, Field, GLYPH, Icon, PageHeading, popupMenu } from "../components";
import { bytes, cacheSize, duration, mhz, percent } from "../lib/format";
import {
  coreSeries,
  hardware,
  cpuSeries,
  diskSeries,
  gpuSeries,
  memSeries,
  netSeries,
  snapshot,
} from "../lib/state";
import {
  bodyWeight,
  COLOR_MOTION,
  fs,
  motion,
  tracking,
  ui,
  uiFont,
} from "../lib/theme";
import type { CpuTopology, DiskInfo, NetInfo } from "../lib/types";
import { t, tr } from "../lib/i18n";

type Resource = "CPU" | "Memory" | "Disk" | "Network" | "GPU";

const RESOURCES: Resource[] = ["CPU", "Memory", "Disk", "Network", "GPU"];

const selected = signal<Resource>("CPU");
/** CPU page: the overall line, or a small graph per logical processor. */
const perCore = signal(false);

/** The CPU's hardware shape, read once: it does not change while we run. */
const topology = signal<CpuTopology>(readTopology());

function readTopology(): CpuTopology {
  try {
    const parsed = JSON.parse(Actions.cpuTopology()) as Partial<CpuTopology>;
    return {
      physical_cores: parsed.physical_cores ?? 0,
      performance_cores: parsed.performance_cores ?? 0,
      efficiency_cores: parsed.efficiency_cores ?? 0,
      logical: parsed.logical ?? 0,
      hybrid: parsed.hybrid ?? false,
      l1_bytes: parsed.l1_bytes ?? 0,
      l1_caches: parsed.l1_caches ?? 0,
      l2_bytes: parsed.l2_bytes ?? 0,
      l2_caches: parsed.l2_caches ?? 0,
      l3_bytes: parsed.l3_bytes ?? 0,
      l3_caches: parsed.l3_caches ?? 0,
    };
  } catch {
    return {
      physical_cores: 0,
      performance_cores: 0,
      efficiency_cores: 0,
      logical: 0,
      hybrid: false,
      l1_bytes: 0,
      l1_caches: 0,
      l2_bytes: 0,
      l2_caches: 0,
      l3_bytes: 0,
      l3_caches: 0,
    };
  }
}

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
function Chart(props: { series: () => number[]; max: number; color: string; height?: number }) {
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
      style={{ height: props.height ?? 200, width: "100%" }}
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
        ...motion(160, COLOR_MOTION),
      }}
      hoverStyle={{ backgroundColor: ui().hover }}
    >
      <Icon
        glyph={GLYPHS[props.resource]}
        size={16}
        color={selected() === props.resource ? ui().railActive : ui().muted}
      />
      <View style={{ flex: 1, gap: 1 }}>
        <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().text }}>{props.resource}</Text>
        <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted, numberOfLines: 1 }}>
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
            backgroundColor: ui().page,
          }}
        >
          <Scroll style={{ flex: 1 }} contentStyle={{ gap: 2 }}>
            {RESOURCES.map((item) => (
              <ResourceRow resource={item} />
            ))}
          </Scroll>
        </View>
        <Scroll
          testID="performance-details"
          style={{ flex: 1 }}
          contentStyle={{ gap: 14, paddingBottom: 8, paddingRight: 4 }}
        >
          <View style={{ flexDirection: "row", alignItems: "flex-end", gap: 10 }}>
            <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(34), fontWeight: "600", color: ui().text }}>
              {selected() === "Network"
                ? `${info().value.toFixed(1)}`
                : `${info().value.toFixed(0)}`}
            </Text>
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(14), color: ui().muted, paddingBottom: 6 }}>
              {info().unit}
            </Text>
            <View style={{ flex: 1 }} />
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted, paddingBottom: 8, numberOfLines: 1 }}>
              {info().caption}
            </Text>
          </View>
          <View
            onContextMenu={(event) =>
              selected() === "CPU"
                ? popupMenu(event, [
                    {
                      label: t("Overall utilization"),
                      checked: !perCore(),
                      onSelect: () => perCore.set(false),
                    },
                    {
                      label: t("Logical processors"),
                      checked: perCore(),
                      onSelect: () => perCore.set(true),
                    },
                  ])
                : undefined
            }
            style={{
              borderWidth: 1,
              borderColor: ui().border,
              borderRadius: 8,
              padding: 12,
              gap: 8,
            }}
          >
            <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(13), fontWeight: "600", color: ui().text }}>
              {`${tr(selected())} ${t("Utilization")}`}
            </Text>
            {selected() === "CPU" && perCore() ? (
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 10 }}>
                {snap().cores.map((usage, index) => (
                  <View style={{ minWidth: 96, flexGrow: 1, gap: 2 }}>
                    <View
                      style={{
                        flexDirection: "row",
                        justifyContent: "space-between",
                      }}
                    >
                      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(10), color: ui().muted }}>
                        {`CPU ${index}`}
                      </Text>
                      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(10), color: ui().text }}>
                        {percent(usage)}
                      </Text>
                    </View>
                    <Chart
                      series={() => coreSeries()[index] ?? []}
                      max={100}
                      color={color()}
                      height={44}
                    />
                  </View>
                ))}
              </View>
            ) : (
              <Chart series={seriesOf(selected())} max={info().max} color={color()} />
            )}
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted }}>
              {tr("%{0} utilization % (60s)", tr(selected()))}
            </Text>
          </View>
          <Card title={tr("%{0} details", tr(selected()))}>
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 16 }}>
              {selected() === "CPU" ? (
                <>
                  <Field
                    label={t("Physical cores")}
                    value={String(
                      topology().physical_cores ||
                        snap().physical_cores ||
                        snap().ncpus,
                    )}
                  />
                  {topology().hybrid ? (
                    <>
                      <Field
                        label={t("Performance cores")}
                        value={String(topology().performance_cores)}
                      />
                      <Field
                        label={t("Efficiency cores")}
                        value={String(topology().efficiency_cores)}
                      />
                    </>
                  ) : null}
                  <Field label={t("Logical processors")} value={String(snap().ncpus)} />
                  <Field
                    label={t("L1 cache")}
                    value={cacheSize(topology().l1_bytes, topology().l1_caches)}
                  />
                  <Field
                    label={t("L2 cache")}
                    value={cacheSize(topology().l2_bytes, topology().l2_caches)}
                  />
                  <Field
                    label={t("L3 cache")}
                    value={cacheSize(topology().l3_bytes, topology().l3_caches)}
                  />
                  <Field label={t("Speed")} value={mhz(snap().cpu_freq_mhz)} />
                  <Field label={t("Processes")} value={String(snap().procs.length)} />
                  <Field label={t("Threads")} value={String(snap().thread_count)} />
                  <Field label={t("Handles")} value={String(snap().handles_total)} />
                  <Field label={t("Uptime")} value={duration(snap().uptime)} />
                </>
              ) : null}
              {selected() === "Memory" ? (
                <>
                  <Field
                    label={t("Memory type")}
                    value={
                      hardware().memory_type
                        ? `${hardware().memory_type}${
                            hardware().memory_speed
                              ? ` · ${hardware().memory_speed} MT/s`
                              : ""
                          }`
                        : "—"
                    }
                  />
                  <Field
                    label={t("Slots")}
                    value={`${hardware().memory.length} / ${hardware().memory_slots || hardware().memory.length}`}
                  />
                  <Field label={t("In use")} value={bytes(snap().mem_used)} />
                  <Field label="Total" value={bytes(snap().mem_total)} />
                  <Field label="Available" value={bytes(snap().mem_available)} />
                  <Field
                    label="Committed"
                    value={`${bytes(snap().commit)} / ${bytes(snap().commit_limit)}`}
                  />
                  <Field label="Cached" value={bytes(snap().cache_bytes)} />
                  <Field label="Paged pool" value={bytes(snap().pool_paged)} />
                  <Field label="Non-paged pool" value={bytes(snap().pool_nonpaged)} />
                  <View style={{ minWidth: 320, flexGrow: 1, gap: 0 }}>
                    <View
                      style={{
                        flexDirection: "row",
                        gap: 8,
                        paddingTop: 6,
                        paddingBottom: 6,
                        borderBottomWidth: 1,
                        borderColor: ui().border,
                      }}
                    >
                      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), flex: 2, fontSize: fs(11), color: ui().muted }}>
                        {t("Modules")}
                      </Text>
                      <Text
                        style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                          width: 84,
                          fontSize: fs(11),
                          color: ui().muted,
                          textAlign: "right",
                        }}
                      >
                        {t("Capacity")}
                      </Text>
                      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), width: 84, fontSize: fs(11), color: ui().muted }}>
                        {t("Speed")}
                      </Text>
                      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), flex: 1, fontSize: fs(11), color: ui().muted }}>
                        {t("Manufacturer")}
                      </Text>
                    </View>
                    {hardware().memory.map((module) => (
                      <View
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          gap: 8,
                          height: 30,
                          borderBottomWidth: 1,
                          borderColor: ui().border,
                        }}
                      >
                        <Text
                          style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                            flex: 2,
                            fontSize: fs(12),
                            color: ui().text,
                            numberOfLines: 1,
                            textOverflow: "ellipsis",
                          }}
                        >
                          {module.locator || "—"}
                        </Text>
                        <Text
                          style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                            width: 84,
                            fontSize: fs(12),
                            color: ui().text,
                            textAlign: "right",
                            numberOfLines: 1,
                          }}
                        >
                          {bytes(module.capacity)}
                        </Text>
                        <Text
                          style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                            width: 84,
                            fontSize: fs(12),
                            color: ui().text,
                            numberOfLines: 1,
                          }}
                        >
                          {module.speed ? `${module.speed} MT/s` : "—"}
                        </Text>
                        <Text
                          style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                            flex: 1,
                            fontSize: fs(12),
                            color: ui().muted,
                            numberOfLines: 1,
                            textOverflow: "ellipsis",
                          }}
                        >
                          {module.manufacturer || "—"}
                        </Text>
                      </View>
                    ))}
                  </View>
                </>
              ) : null}
              {selected() === "Disk" ? (
                <>
                  <Field
                    label={t("Model")}
                    value={hardware().physical_disks.join(" · ") || "—"}
                  />
                  <Field label="Active time" value={percent(snap().disk_active, 1)} />
                  <Field
                    label="Average response time"
                    value={`${snap().disk_latency_ms.toFixed(1)} ms`}
                  />
                  <View
                    style={{
                      width: "100%",
                      flexDirection: "row",
                      gap: 8,
                      paddingBottom: 4,
                      borderBottomWidth: 1,
                      borderColor: ui().border,
                    }}
                  >
                    <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), flex: 1, fontSize: fs(11), color: ui().muted }}>
                      {t("Volumes")}
                    </Text>
                    <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), width: 90, fontSize: fs(11), color: ui().muted }}>
                      {t("File system")}
                    </Text>
                    <Text
                      style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                        width: 190,
                        fontSize: fs(11),
                        color: ui().muted,
                        textAlign: "right",
                      }}
                    >
                      {t("Used space")}
                    </Text>
                  </View>
                  {(hardware().volumes.length
                    ? hardware().volumes
                    : snap().disks.map((disk) => ({
                        mount: disk.mount,
                        label: disk.name,
                        file_system: "",
                        total: disk.total,
                        free: disk.available,
                      }))
                  ).map((volume) => {
                    const used = Math.max(0, volume.total - volume.free);
                    const ratio = volume.total ? used / volume.total : 0;
                    return (
                      <View style={{ minWidth: 280, flexGrow: 1, gap: 5 }}>
                        <View
                          style={{
                            flexDirection: "row",
                            alignItems: "center",
                            gap: 8,
                          }}
                        >
                          <Text
                            style={{ fontFamily: uiFont(), letterSpacing: tracking(),
                              fontSize: fs(13),
                              fontWeight: "600",
                              color: ui().text,
                              numberOfLines: 1,
                            }}
                          >
                            {`${volume.mount}${volume.label ? ` · ${volume.label}` : ""}`}
                          </Text>
                          <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted }}>
                            {volume.file_system || "—"}
                          </Text>
                          <View style={{ flex: 1 }} />
                          <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted }}>
                            {`${bytes(used)} / ${bytes(volume.total)} · ${percent(ratio * 100)}`}
                          </Text>
                        </View>
                        <Bar ratio={ratio} />
                      </View>
                    );
                  })}
                </>
              ) : null}
              {selected() === "Network" ? (
                <>
                  {hardware().adapters.map((adapter) => {
                    const rate = snap().nets.find(
                      (net) =>
                        net.name === adapter.name ||
                        adapter.name.includes(net.name) ||
                        net.name.includes(adapter.name.split(" ")[0]),
                    );
                    return (
                      <View style={{ minWidth: 300, flexGrow: 1, gap: 4 }}>
                        <Text
                          style={{ fontFamily: uiFont(), letterSpacing: tracking(),
                            fontSize: fs(13),
                            fontWeight: "600",
                            color: ui().text,
                            numberOfLines: 1,
                            textOverflow: "ellipsis",
                          }}
                        >
                          {adapter.name}
                        </Text>
                        <Field label={t("IP address")} value={adapter.ips.join(" · ") || "—"} />
                        <Field label={t("MAC")} value={adapter.mac || "—"} />
                        <Field
                          label={t("DHCP")}
                          value={adapter.dhcp ? t("Enabled") : t("Disabled")}
                        />
                        <Field label={t("Gateway")} value={adapter.gateway || "—"} />
                        <Field
                          label={t("Receive")}
                          value={
                            rate
                              ? `${(rate.rx_rate / 1024).toFixed(0)} KB/s`
                              : "—"
                          }
                        />
                        <Field
                          label={t("Send")}
                          value={
                            rate
                              ? `${(rate.tx_rate / 1024).toFixed(0)} KB/s`
                              : "—"
                          }
                        />
                      </View>
                    );
                  })}
                  <Field label={t("Adapters")} value={String(hardware().adapters.length)} />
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
        </Scroll>
      </View>
    </View>
  );
}
