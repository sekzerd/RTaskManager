// Processes: the default page. Every process, folded into applications by
// executable, sorted by the column the user picked, with the resource
// columns heat-washed like Task Manager's own.

import { computed, List, Scroll, signal, Text, View } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Card,
  Cell,
  Empty,
  Field,
  GLYPH,
  Icon,
  PageHeading,
  popupMenu,
  ProcIcon,
  TableFrame,
  TableHead,
  ToolButton,
  type Column,
} from "../components";
import { bytes, percent, rate, startMoment } from "../lib/format";
import { act, searchQuery, snapshot } from "../lib/state";
import { ui, wash } from "../lib/theme";
import type { ProcRow } from "../lib/types";
import { t, tr } from "../lib/i18n";

type SortKey = "name" | "status" | "cpu" | "mem" | "disk" | "net" | "gpu";

export interface RowItem {
  kind: "section" | "app" | "proc";
  key: string;
  title: string;
  count: number;
  depth: number;
  row: ProcRow | null;
  sum: Totals;
  group: string;
  has_window: boolean;
  efficiency: boolean;
  topmost: boolean;
}

const sortBy = signal<SortKey>("cpu");
const descending = signal(true);
const collapsed = signal<string[]>([]);
export const selectedPid = signal(0);

function columns(): Column[] {
  return [
  { key: "name", label: t("Name"), width: 0 },
  { key: "status", label: t("Status"), width: 84 },
  { key: "cpu", label: t("CPU"), width: 72, align: "right" },
  { key: "mem", label: t("Memory"), width: 92, align: "right" },
  { key: "disk", label: t("Disk"), width: 88, align: "right" },
  { key: "net", label: t("Network"), width: 84, align: "right" },
  { key: "gpu", label: t("GPU"), width: 62, align: "right" },
];
}

interface Totals {
  cpu: number;
  mem: number;
  disk: number;
  net: number;
  gpu: number;
}

function totals(rows: ProcRow[]): Totals {
  return rows.reduce<Totals>(
    (sum, row) => ({
      cpu: sum.cpu + row.cpu,
      mem: sum.mem + row.mem,
      disk: sum.disk + row.disk_read + row.disk_write,
      net: sum.net + row.net_rx + row.net_tx,
      gpu: sum.gpu + row.gpu,
    }),
    { cpu: 0, mem: 0, disk: 0, net: 0, gpu: 0 },
  );
}

function metric(row: ProcRow, key: SortKey): number | string {
  switch (key) {
    case "name":
      return row.name.toLowerCase();
    case "status":
      return row.status;
    case "cpu":
      return row.cpu;
    case "mem":
      return row.mem;
    case "disk":
      return row.disk_read + row.disk_write;
    case "net":
      return row.net_rx + row.net_tx;
    default:
      return row.gpu;
  }
}

function metricOf(t: Totals, key: SortKey): number {
  switch (key) {
    case "cpu":
      return t.cpu;
    case "mem":
      return t.mem;
    case "disk":
      return t.disk;
    case "gpu":
      return t.gpu;
    default:
      return t.cpu;
  }
}

/** Folds the snapshot into the sections, groups and rows the list shows. */
function buildRows(): RowItem[] {
  const snap = snapshot();
  const query = searchQuery().trim().toLowerCase();
  const key = sortBy();
  const desc = descending();
  const closed = collapsed();
  const out: RowItem[] = [];

  const visible = snap.procs.filter(
    (row) =>
      !query ||
      row.name.toLowerCase().includes(query) ||
      row.exe.toLowerCase().includes(query) ||
      String(row.pid) === query,
  );

  const groups = new Map<string, ProcRow[]>();
  for (const row of visible) {
    const group = row.exe ? row.exe.toLowerCase() : `name:${row.name}`;
    const list = groups.get(group);
    if (list) list.push(row);
    else groups.set(group, [row]);
  }

  const apps: [string, ProcRow[]][] = [];
  const background: [string, ProcRow[]][] = [];
  for (const entry of groups) {
    const isApp = entry[1].some((row) => row.has_window);
    (isApp ? apps : background).push(entry);
  }

  const order = (list: [string, ProcRow[]][]) =>
    list.sort((left, right) => {
      const a = totals(left[1]);
      const b = totals(right[1]);
      if (key === "name") {
        const aName = left[0];
        const bName = right[0];
        return desc ? bName.localeCompare(aName) : aName.localeCompare(bName);
      }
      const diff = metricOf(b, key) - metricOf(a, key);
      return desc ? diff : -diff;
    });

  order(apps);
  order(background);

  const push = (
    section: string,
    label: string,
    list: [string, ProcRow[]][],
    hasWindow: boolean,
  ) => {
    if (!list.length) return;
    out.push({
      kind: "section",
      key: `section:${section}`,
      title: `${tr(label)} (${list.length})`,
      count: list.length,
      depth: 0,
      row: null,
      sum: totals([]),
      group: "",
      has_window: hasWindow,
      efficiency: false,
      topmost: false,
    });
    for (const [groupKey, members] of list) {
      const sorted = [...members].sort((a, b) => {
        if (key === "name") {
          return desc
            ? b.name.localeCompare(a.name)
            : a.name.localeCompare(b.name);
        }
        const aValue = metric(a, key);
        const bValue = metric(b, key);
        if (typeof aValue === "string" || typeof bValue === "string") {
          return String(aValue).localeCompare(String(bValue));
        }
        return desc ? bValue - aValue : aValue - bValue;
      });
      if (sorted.length === 1) {
        const row = sorted[0];
        out.push({
          kind: "proc",
          key: `proc:${row.pid}`,
          title: row.name,
          count: 1,
          depth: 0,
          row,
          sum: totals([row]),
          group: groupKey,
          has_window: row.has_window,
          efficiency: row.efficiency,
          topmost: row.topmost,
        });
      } else {
        out.push({
          kind: "app",
          key: `app:${groupKey}`,
          title: sorted[0].name.replace(/\.exe$/i, ""),
          count: sorted.length,
          depth: 0,
          row: sorted[0],
          sum: totals(sorted),
          group: groupKey,
          has_window: hasWindow,
          efficiency: sorted.every((row) => row.efficiency),
          topmost: sorted[0].topmost,
        });
        if (!closed.includes(groupKey)) {
          for (const row of sorted) {
            out.push({
              kind: "proc",
              key: `proc:${row.pid}`,
              title: row.name,
              count: 1,
              depth: 1,
              row,
              sum: totals([row]),
              group: groupKey,
              has_window: row.has_window,
              efficiency: row.efficiency,
              topmost: row.topmost,
            });
          }
        }
      }
    }
  };

  push("apps", "Apps", apps, true);
  push("background", "Background processes", background, false);
  return out;
}

function toggleGroup(key: string) {
  collapsed.update((list) =>
    list.includes(key) ? list.filter((item) => item !== key) : [...list, key],
  );
}

function menuFor(item: RowItem): MenuItem[] {
  const row = item.row;
  if (!row) return [];
  const items: MenuItem[] = [];
  if (item.kind === "app") {
    items.push({
      label: collapsed().includes(item.group) ? "Expand" : "Collapse",
      onSelect: () => toggleGroup(item.group),
    });
    items.push({ type: "separator" });
  }
  items.push({
    label: t("End task"),
    shortcut: "delete",
    onSelect: () => {
      if (item.kind === "app") act(Actions.terminateTree(row.pid));
      else act(Actions.terminate(row.pid));
    },
  });
  if (item.kind === "app") {
    items.push({
      label: t("End process tree"),
      onSelect: () => act(Actions.terminateTree(row.pid)),
    });
  }
  items.push({ type: "separator" });
  items.push({
    label: t("Efficiency mode"),
    checked: item.efficiency,
    onSelect: () =>
      act(
        Actions.setEfficiency(row.pid, !item.efficiency),
        item.efficiency
          ? tr("%{0}: efficiency mode off", item.title)
          : tr("%{0}: efficiency mode on", item.title),
      ),
  });
  items.push({
    label: t("Always on top"),
    checked: item.topmost,
    disabled: !row.has_window,
    onSelect: () => act(Actions.setTopmost(row.pid, !item.topmost)),
  });
  if (row.has_window) {
    items.push({
      label: "Switch to",
      onSelect: () => act(Actions.setTopmost(row.pid, row.topmost)),
      disabled: true,
    });
  }
  items.push({ type: "separator" });
  items.push({
    label: t("Create dump file"),
    onSelect: () => {
      const answer = Actions.createDump(row.pid, row.name);
      act(answer);
      try {
        const result = JSON.parse(answer) as { ok: boolean; path?: string };
        if (result.ok && result.path) {
          act(Actions.openLocation(result.path), t("Dump file created"));
        }
      } catch {
        /* the toast already says what failed */
      }
    },
  });
  items.push({
    label: t("Open file location"),
    disabled: !row.exe,
    onSelect: () => act(Actions.openLocation(row.exe)),
  });
  items.push({
    label: t("Search online"),
    onSelect: () => act(Actions.searchOnline(row.name)),
  });
  items.push({
    label: t("Properties"),
    disabled: !row.exe,
    onSelect: () => act(Actions.properties(row.exe)),
  });
  return items;
}

function heatAmount(value: number, largest: number): number {
  if (!largest || !value) return 0;
  const share = value / largest;
  if (share < 0.04) return 0;
  return Math.min(1, 0.12 + share * 0.88);
}

export function ProcessesPage(props: {
  goDetails: (pid: number) => void;
  runTask: () => void;
}) {
  const rows = computed(() => buildRows());
  const largestMem = computed(() =>
    Math.max(1, ...snapshot().procs.map((row) => row.mem)),
  );
  const largestDisk = computed(() =>
    Math.max(
      1,
      ...snapshot().procs.map((row) => row.disk_read + row.disk_write),
    ),
  );
  const chosen = computed(
    () => snapshot().procs.find((row) => row.pid === selectedPid()) ?? null,
  );

  const setSort = (key: string) => {
    const next = key as SortKey;
    if (sortBy() === next) descending.set(!descending());
    else {
      sortBy.set(next);
      descending.set(next !== "name" && next !== "status");
    }
  };

  const rowView = (item: RowItem) => {
    if (item.kind === "section") {
      return (
        <View
          style={{
            height: 30,
            paddingLeft: 12,
            paddingRight: 12,
            flexDirection: "row",
            alignItems: "center",
            backgroundColor: ui().subtle,
            borderTopWidth: 1,
            borderColor: ui().border,
          }}
        >
          <Text style={{ fontSize: 12, color: ui().muted, fontWeight: "600" }}>
            {item.title}
          </Text>
        </View>
      );
    }
    const row = item.row;
    const selected = row ? selectedPid() === row.pid : false;
    const memHeat = row ? heatAmount(row.mem, largestMem()) : 0;
    const diskHeat = row
      ? heatAmount(row.disk_read + row.disk_write, largestDisk())
      : 0;
    return (
      <View
        onPress={() => {
          if (item.kind === "app") toggleGroup(item.group);
          if (row) selectedPid.set(row.pid);
        }}
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          height: 34,
          paddingLeft: 12,
          paddingRight: 12,
          flexDirection: "row",
          alignItems: "center",
          backgroundColor: selected
            ? ui().selected
            : item.kind === "app"
              ? ui().subtle
              : ui().page,
          borderBottomWidth: 1,
          borderColor: ui().border,
        }}
        hoverStyle={{ backgroundColor: ui().hover }}
      >
        <View
          style={{
            flexGrow: 1,
            flexShrink: 1,
            flexDirection: "row",
            alignItems: "center",
            gap: 6,
            paddingLeft: item.depth * 22,
          }}
        >
          {item.kind === "app" ? (
            <Icon
              glyph={
                collapsed().includes(item.group)
                  ? GLYPH.chevronRight
                  : GLYPH.chevronDown
              }
              size={10}
              color={ui().muted}
            />
          ) : null}
          <ProcIcon exe={row?.exe ?? ""} name={item.title} />
          <Text
            style={{
              fontSize: 13,
              color: item.kind === "app" ? ui().muted : ui().text,
              numberOfLines: 1,
              flexShrink: 1,
            }}
          >
            {item.title}
          </Text>
          {item.efficiency ? (
            <Icon glyph={GLYPH.leaf} size={12} color={ui().accent} />
          ) : null}
          {item.count > 1 ? (
            <Text style={{ fontSize: 12, color: ui().muted }}>
              {`(${item.count})`}
            </Text>
          ) : null}
        </View>
        <Cell
          width={84}
          text={item.kind === "app" ? "" : (row?.status ?? "")}
          muted
        />
        <View
          style={{
            width: 72,
            height: "100%",
            alignItems: "flex-end",
            justifyContent: "center",
          }}
        >
          <Text style={{ fontSize: 13, color: ui().text }}>
            {percent(item.sum.cpu)}
          </Text>
        </View>
        <Cell
          width={92}
          align="right"
          text={bytes(item.sum.mem)}
          background={
            memHeat
              ? wash(ui().page, ui().heat, memHeat)
              : undefined
          }
        />
        <Cell
          width={88}
          align="right"
          text={bytes(item.sum.disk)}
          background={diskHeat ? wash(ui().page, ui().heat, diskHeat) : undefined}
        />
        <Cell
          width={84}
          align="right"
          text={rate(item.sum.net)}
          muted={!item.sum.net}
        />
        <Cell
          width={62}
          align="right"
          text={item.kind === "app" ? "" : percent(row?.gpu ?? 0)}
          muted
        />
      </View>
    );
  };

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading title={t("Processes")} subtitle={tr("%{0} processes", snapshot().procs.length)}>
        <ToolButton label={t("Run new task")} glyph={GLYPH.plus} onPress={props.runTask} />
        <ToolButton
          label={t("End task")}
          glyph={GLYPH.close}
          disabled={!chosen()}
          onPress={() => chosen() && act(Actions.terminate(chosen()!.pid))}
        />
        <ToolButton
          label={t("Efficiency mode")}
          glyph={GLYPH.leaf}
          disabled={!chosen()}
          onPress={() => {
            const row = chosen();
            if (row) act(Actions.setEfficiency(row.pid, !row.efficiency));
          }}
        />
      </PageHeading>
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 12, gap: 12 }}>
        <TableFrame>
          <TableHead
            columns={columns()}
            sort={sortBy()}
            descending={descending()}
            onSort={setSort}
          />
          <List
            each={rows()}
            keyExtractor={(item) => item.key}
            style={{ flex: 1 }}
            empty={<Empty text={t("No processes match the search")} />}
          >
            {(item) => rowView(item())}
          </List>
        </TableFrame>
        {chosen() ? <ProcessCard row={chosen()!} goDetails={props.goDetails} /> : null}
      </View>
    </View>
  );
}

function ProcessCard(props: { row: ProcRow; goDetails: (pid: number) => void }) {
  return (
    <Card style={{ flexShrink: 0 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
        <ProcIcon exe={props.row.exe} name={props.row.name} />
        <Text style={{ fontSize: 14, fontWeight: "600", color: ui().text }}>
          {props.row.name}
        </Text>
        <View style={{ flex: 1 }} />
        <ToolButton
          label={t("Details")}
          onPress={() => props.goDetails(props.row.pid)}
        />
      </View>
      <Scroll style={{ maxHeight: 120 }}>
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 14 }}>
          <Field label={t("Status")} value={props.row.status} />
          <Field label={t("User name")} value={props.row.user || "—"} />
          <Field label={t("PID")} value={String(props.row.pid)} />
          <Field label={t("CPU")} value={percent(props.row.cpu)} />
          <Field label={t("Memory")} value={bytes(props.row.mem)} />
          <Field label={t("GPU")} value={percent(props.row.gpu)} />
          <Field
            label={t("Network")}
            value={`↓ ${rate(props.row.net_rx)} · ↑ ${rate(props.row.net_tx)}`}
          />
          <Field label={t("Started")} value={startMoment(props.row.start_time)} />
          <Field label={t("Location")} value={props.row.exe || "—"} />
        </View>
      </Scroll>
    </Card>
  );
}
