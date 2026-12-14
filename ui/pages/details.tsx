// Details: every process with its full column set, the page Task Manager
// opens when you pick "Go to details" on another tab.

import { Clipboard, computed, List, Scroll, signal, Text, View, windowSize } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Cell,
  CellSlot,
  DetailsBar,
  Empty,
  Field,
  GLYPH,
  PageHeading,
  popupMenu,
  ProcIcon,
  createColumnLayout,
  ROW_PADDING,
  TableFrame,
  TableHead,
  tableRowWidth,
  ToolButton,
  type Column,
} from "../components";
import { bytes, percent, rate, startMoment } from "../lib/format";
import { act, searchQuery, snapshot } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import type { ProcRow } from "../lib/types";
import { t, tr } from "../lib/i18n";

type SortKey =
  | "name"
  | "pid"
  | "status"
  | "user"
  | "cpu"
  | "mem"
  | "virt"
  | "disk"
  | "gpu"
  | "threads"
  | "handles"
  | "start";

function columns(): Column[] {
  return [
  { key: "name", label: t("Name"), width: 0, minWidth: 170, maxWidth: 300 },
  { key: "pid", label: t("PID"), width: 64, align: "right" },
  { key: "status", label: t("Status"), width: 84 },
  { key: "user", label: t("User name"), width: 0, minWidth: 130, maxWidth: 240 },
  { key: "cpu", label: t("CPU"), width: 62, align: "right" },
  { key: "mem", label: t("Memory"), width: 84, align: "right" },
  { key: "virt", label: t("Virtual memory"), width: 84, align: "right" },
  { key: "disk", label: t("Disk"), width: 74, align: "right" },
  { key: "gpu", label: t("GPU"), width: 52, align: "right" },
  { key: "threads", label: t("Threads"), width: 64, align: "right" },
  { key: "handles", label: t("Handles"), width: 64, align: "right" },
  { key: "start", label: t("Started"), width: 84, align: "right" },
];
}

const sortBy = signal<SortKey>("name");
const descending = signal(false);
const selected = signal(0);
/** The table viewport's inner width, measured by TableFrame. */
const frameWidth = signal(0);
const columnLayout = createColumnLayout("details", columns);

function sortValue(row: ProcRow, key: SortKey): number | string {
  switch (key) {
    case "pid":
      return row.pid;
    case "status":
      return row.status;
    case "user":
      return row.user.toLowerCase();
    case "cpu":
      return row.cpu;
    case "mem":
      return row.mem;
    case "virt":
      return row.virt;
    case "disk":
      return row.disk_read + row.disk_write;
    case "gpu":
      return row.gpu;
    case "threads":
      return row.threads;
    case "handles":
      return row.handles;
    case "start":
      return row.start_time;
    default:
      return row.name.toLowerCase();
  }
}

function menuFor(row: ProcRow): MenuItem[] {
  return [
    {
      label: t("End task"),
      shortcut: "delete",
      onSelect: () => act(Actions.terminate(row.pid)),
    },
    {
      label: t("End process tree"),
      onSelect: () => act(Actions.terminateTree(row.pid)),
    },
    { type: "separator" },
    {
      label: t("Efficiency mode"),
      checked: row.efficiency,
      onSelect: () => act(Actions.setEfficiency(row.pid, !row.efficiency)),
    },
    {
      label: t("Always on top"),
      checked: row.topmost,
      disabled: !row.has_window,
      onSelect: () => act(Actions.setTopmost(row.pid, !row.topmost)),
    },
    { type: "separator" },
    {
      label: t("Create dump file"),
      onSelect: () => act(Actions.createDump(row.pid, row.name)),
    },
    {
      label: t("Open file location"),
      disabled: !row.exe,
      onSelect: () => act(Actions.openLocation(row.exe)),
    },
    {
      label: t("Search online"),
      onSelect: () => act(Actions.searchOnline(row.name)),
    },
    { type: "separator" },
    {
      label: t("Copy"),
      onSelect: () =>
        void Clipboard.writeText(
          [
            row.name,
            row.pid,
            row.status,
            row.user,
            row.cpu.toFixed(1),
            row.mem,
            row.virt,
            row.threads,
            row.handles,
            row.exe,
          ].join("\t"),
        ),
    },
    {
      label: t("Properties"),
      disabled: !row.exe,
      onSelect: () => act(Actions.properties(row.exe)),
    },
  ];
}

export function DetailsPage(props: { pid: number }) {
  const rows = computed(() => {
    const query = searchQuery().trim().toLowerCase();
    const key = sortBy();
    const desc = descending();
    const list = snapshot().procs.filter(
      (row) =>
        !query ||
        row.name.toLowerCase().includes(query) ||
        row.exe.toLowerCase().includes(query) ||
        row.user.toLowerCase().includes(query) ||
        String(row.pid) === query,
    );
    return [...list].sort((a, b) => {
      const left = sortValue(a, key);
      const right = sortValue(b, key);
      if (typeof left === "number" && typeof right === "number") {
        return desc ? right - left : left - right;
      }
      const diff = String(left).localeCompare(String(right));
      return desc ? -diff : diff;
    });
  });
  const active = computed(() => selected() || props.pid);
  const chosen = computed(
    () => snapshot().procs.find((row) => row.pid === active()) ?? null,
  );
  const layout = computed(() => {
    const inner = frameWidth() || windowSize().width - 98;
    return columnLayout.layout(Math.max(0, inner) - ROW_PADDING * 2);
  });

  const row = (item: ProcRow, cols: () => Column[]) => {
    const isActive = active() === item.pid;
    const cell = (col: Column) => {
      switch (col.key) {
        case "name":
          return (
            <View
              style={{
                width: col.width,
                flexShrink: 0,
                flexDirection: "row",
                alignItems: "center",
                gap: 7,
                overflow: "hidden",
              }}
            >
              <ProcIcon exe={item.exe} name={item.name} />
              <Text
                style={{
                  fontFamily: uiFont(),
                  fontWeight: bodyWeight(),
                  letterSpacing: tracking(),
                  fontSize: fs(13),
                  color: ui().text,
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                  flexShrink: 1,
                  minWidth: 0,
                }}
              >
                {item.name}
              </Text>
            </View>
          );
        case "pid":
          return <Cell width={col.width} align="right" text={String(item.pid)} muted />;
        case "status":
          return <Cell width={col.width} text={item.status} />;
        case "user":
          return <Cell width={col.width} text={item.user || "—"} muted />;
        case "cpu":
          return <Cell width={col.width} align="right" text={percent(item.cpu, 1)} />;
        case "mem":
          return <Cell width={col.width} align="right" text={bytes(item.mem)} />;
        case "virt":
          return <Cell width={col.width} align="right" text={bytes(item.virt)} muted />;
        case "disk":
          return (
            <Cell
              width={col.width}
              align="right"
              text={bytes(item.disk_read + item.disk_write)}
              muted
            />
          );
        case "gpu":
          return <Cell width={col.width} align="right" text={percent(item.gpu)} muted />;
        case "threads":
          return <Cell width={col.width} align="right" text={String(item.threads)} muted />;
        case "handles":
          return <Cell width={col.width} align="right" text={String(item.handles)} muted />;
        case "start":
          return (
            <Cell
              width={col.width}
              align="right"
              text={startMoment(item.start_time)}
              muted
            />
          );
        default:
          return null;
      }
    };
    return (
      <View
        onPress={() => selected.set(item.pid)}
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          width: tableRowWidth(cols()),
          height: 34,
          flexShrink: 0,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: ROW_PADDING,
          paddingRight: ROW_PADDING,
          backgroundColor: isActive ? ui().selected : ui().page,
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
      <PageHeading
        title={t("Details")}
        subtitle={tr("%{0} processes", rows().length)}
      >
        <ToolButton
          label={t("End task")}
          glyph={GLYPH.close}
          disabled={!chosen()}
          onPress={() => chosen() && act(Actions.terminate(chosen()!.pid))}
        />
      </PageHeading>
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 12, gap: 12 }}>
        <TableFrame onLayout={(event) => frameWidth.set(event.bounds.size.width - 2)}>
          <Scroll
            horizontal
            testID="details-scroll"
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
              onSort={(key) => {
                const next = key as SortKey;
                if (sortBy() === next) descending.set(!descending());
                else {
                  sortBy.set(next);
                  descending.set(next !== "name" && next !== "status" && next !== "user");
                }
              }}
            />
            <List
              each={rows()}
              keyExtractor={(item) => String(item.pid)}
              style={{ flex: 1 }}
              empty={<Empty text={t("No processes match the search")} />}
            >
              {(item) => row(item(), layout)}
            </List>
          </Scroll>
        </TableFrame>
        {chosen() ? (
          <DetailsBar
            icon={<ProcIcon exe={chosen()!.exe} name={chosen()!.name} />}
            title={chosen()!.name}
            fields={[
              { label: "PID", value: String(chosen()!.pid) },
              { label: t("Status"), value: tr(chosen()!.status) },
              { label: t("User name"), value: chosen()!.user || "—" },
              { label: t("CPU"), value: percent(chosen()!.cpu, 1) },
              { label: t("Memory"), value: bytes(chosen()!.mem) },
              { label: t("Virtual memory"), value: bytes(chosen()!.virt) },
              { label: t("Threads"), value: String(chosen()!.threads) },
              { label: t("Handles"), value: String(chosen()!.handles) },
              { label: t("Network"), value: `↓ ${rate(chosen()!.net_rx)} · ↑ ${rate(chosen()!.net_tx)}` },
              { label: t("Location"), value: chosen()!.exe || "—" },
            ]}
          />
        ) : null}
      </View>
    </View>
  );
}
