// Processes: the default page. Every process, folded into applications by
// executable, sorted by the column the user picked, with the resource
// columns heat-washed like Task Manager's own.

import { computed, List, Scroll, signal, Text, View, windowSize } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Cell,
  CellSlot,
  createColumnLayout,
  Empty,
  GLYPH,
  Icon,
  PageHeading,
  popupMenu,
  ProcIcon,
  ROW_PADDING,
  TableFrame,
  TableHead,
  tableRowWidth,
  ToolButton,
  type Column,
} from "../components";
import { bytes, percent, rate } from "../lib/format";
import { act, searchQuery, snapshot } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont, wash } from "../lib/theme";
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
  { key: "name", label: t("Name"), width: 0, minWidth: 180, maxWidth: 320 },
  { key: "status", label: t("Status"), width: 84 },
  { key: "cpu", label: t("CPU"), width: 72, align: "right" },
  { key: "mem", label: t("Memory"), width: 92, align: "right" },
  { key: "disk", label: t("Disk"), width: 88, align: "right" },
  { key: "net", label: t("Network"), width: 84, align: "right" },
  { key: "gpu", label: t("GPU"), width: 62, align: "right" },
];
}

/** The table viewport's inner width, measured by TableFrame. */
const frameWidth = signal(0);
const columnLayout = createColumnLayout("processes", columns);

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

/**
 * Toggles a group (or selects a process) from anywhere in the row. Every
 * column carries the same handler, and a repeat within 250 ms is ignored: a
 * press that reaches both a cell and the row must not undo itself.
 */
let lastPress = { key: "", at: 0 };

function pressRow(item: RowItem) {
  const now = Date.now();
  if (lastPress.key === item.key && now - lastPress.at < 250) return;
  lastPress = { key: item.key, at: now };
  if (item.kind === "app") toggleGroup(item.group);
  if (item.row) selectedPid.set(item.row.pid);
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
  const layout = computed(() => {
    const inner = frameWidth() || windowSize().width - 98;
    return columnLayout.layout(Math.max(0, inner) - ROW_PADDING * 2);
  });

  const setSort = (key: string) => {
    const next = key as SortKey;
    if (sortBy() === next) descending.set(!descending());
    else {
      sortBy.set(next);
      descending.set(next !== "name" && next !== "status");
    }
  };

  const rowView = (item: RowItem, cols: () => Column[]) => {
    if (item.kind === "section") {
      return (
        <View
          style={{
            width: tableRowWidth(cols()),
            height: 30,
            flexShrink: 0,
            paddingLeft: ROW_PADDING,
            paddingRight: ROW_PADDING,
            flexDirection: "row",
            alignItems: "center",
            backgroundColor: ui().subtle,
            borderTopWidth: 1,
            borderColor: ui().border,
          }}
        >
          <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted, fontWeight: "600" }}>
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
    const cell = (col: Column) => {
      switch (col.key) {
        case "name":
          return (
            <View
              onPress={() => pressRow(item)}
              style={{
                width: col.width,
                flexShrink: 0,
                flexDirection: "row",
                alignItems: "center",
                gap: 6,
                paddingLeft: item.depth * 22,
                overflow: "hidden",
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
                  fontFamily: uiFont(),
                  fontWeight: bodyWeight(),
                  letterSpacing: tracking(),
                  fontSize: fs(13),
                  color: item.kind === "app" ? ui().muted : ui().text,
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                  flexShrink: 1,
                  minWidth: 0,
                }}
              >
                {item.title}
              </Text>
              {item.efficiency ? (
                <Icon glyph={GLYPH.leaf} size={12} color={ui().accent} />
              ) : null}
              {item.count > 1 ? (
                <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted, flexShrink: 0 }}>
                  {`(${item.count})`}
                </Text>
              ) : null}
            </View>
          );
        case "status":
          return (
            <Cell
              width={col.width}
              text={item.kind === "app" ? "" : tr(row?.status ?? "")}
              muted
              onPress={() => pressRow(item)}
            />
          );
        case "cpu":
          return (
            <Cell
              width={col.width}
              align="right"
              text={percent(item.sum.cpu)}
              onPress={() => pressRow(item)}
            />
          );
        case "mem":
          return (
            <Cell
              width={col.width}
              align="right"
              onPress={() => pressRow(item)}
              text={bytes(item.sum.mem)}
              background={
                memHeat ? wash(ui().page, ui().heat, memHeat) : undefined
              }
            />
          );
        case "disk":
          return (
            <Cell
              width={col.width}
              align="right"
              onPress={() => pressRow(item)}
              text={bytes(item.sum.disk)}
              background={
                diskHeat ? wash(ui().page, ui().heat, diskHeat) : undefined
              }
            />
          );
        case "net":
          return (
            <Cell
              width={col.width}
              align="right"
              onPress={() => pressRow(item)}
              text={rate(item.sum.net)}
              muted={!item.sum.net}
            />
          );
        case "gpu":
          return (
            <Cell
              width={col.width}
              align="right"
              onPress={() => pressRow(item)}
              text={item.kind === "app" ? "" : percent(row?.gpu ?? 0)}
              muted
            />
          );
        default:
          return null;
      }
    };
    return (
      <View
        onPress={() => pressRow(item)}
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          width: tableRowWidth(cols()),
          height: 34,
          flexShrink: 0,
          paddingLeft: ROW_PADDING,
          paddingRight: ROW_PADDING,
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
        {cols().map((col, index) => (
          <CellSlot width={col.width} last={index === cols().length - 1}>
            {cell(col)}
          </CellSlot>
        ))}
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
        <TableFrame onLayout={(event) => frameWidth.set(event.bounds.size.width - 2)}>
          <Scroll
            horizontal
            testID="processes-scroll"
            style={{ flex: 1 }}
            contentStyle={{
              flexDirection: "column",
              width: tableRowWidth(layout()),
              flexGrow: 1,
            }}
          >
            <TableHead
              columns={layout()}
              controller={columnLayout}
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
              {(item) => rowView(item(), layout)}
            </List>
          </Scroll>
        </TableFrame>
      </View>
    </View>
  );
}
