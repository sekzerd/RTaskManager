// Details: every process with its full column set, the page Task Manager
// opens when you pick "Go to details" on another tab.

import { Clipboard, computed, List, signal, Text, View } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Card,
  Cell,
  Empty,
  Field,
  GLYPH,
  PageHeading,
  popupMenu,
  ProcIcon,
  TableFrame,
  TableHead,
  ToolButton,
  type Column,
} from "../components";
import { bytes, percent, startMoment } from "../lib/format";
import { act, searchQuery, snapshot } from "../lib/state";
import { ui } from "../lib/theme";
import type { ProcRow } from "../lib/types";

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

const COLUMNS: Column[] = [
  { key: "name", label: "Name", width: 0 },
  { key: "pid", label: "PID", width: 64, align: "right" },
  { key: "status", label: "Status", width: 84 },
  { key: "user", label: "User name", width: 0 },
  { key: "cpu", label: "CPU", width: 62, align: "right" },
  { key: "mem", label: "Memory", width: 84, align: "right" },
  { key: "virt", label: "Virtual", width: 84, align: "right" },
  { key: "disk", label: "Disk", width: 74, align: "right" },
  { key: "gpu", label: "GPU", width: 52, align: "right" },
  { key: "threads", label: "Threads", width: 64, align: "right" },
  { key: "handles", label: "Handles", width: 64, align: "right" },
  { key: "start", label: "Started", width: 84, align: "right" },
];

const sortBy = signal<SortKey>("name");
const descending = signal(false);
const selected = signal(0);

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
      label: "End task",
      shortcut: "delete",
      onSelect: () => act(Actions.terminate(row.pid)),
    },
    {
      label: "End process tree",
      onSelect: () => act(Actions.terminateTree(row.pid)),
    },
    { type: "separator" },
    {
      label: "Efficiency mode",
      checked: row.efficiency,
      onSelect: () => act(Actions.setEfficiency(row.pid, !row.efficiency)),
    },
    {
      label: "Always on top",
      checked: row.topmost,
      disabled: !row.has_window,
      onSelect: () => act(Actions.setTopmost(row.pid, !row.topmost)),
    },
    { type: "separator" },
    {
      label: "Create dump file",
      onSelect: () => act(Actions.createDump(row.pid, row.name)),
    },
    {
      label: "Open file location",
      disabled: !row.exe,
      onSelect: () => act(Actions.openLocation(row.exe)),
    },
    {
      label: "Search online",
      onSelect: () => act(Actions.searchOnline(row.name)),
    },
    { type: "separator" },
    {
      label: "Copy",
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
      label: "Properties",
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

  const row = (item: ProcRow) => {
    const isActive = active() === item.pid;
    return (
      <View
        onPress={() => selected.set(item.pid)}
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          height: 34,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: 12,
          paddingRight: 12,
          backgroundColor: isActive ? ui().selected : ui().page,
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
            gap: 7,
          }}
        >
          <ProcIcon exe={item.exe} name={item.name} />
          <Text style={{ fontSize: 13, color: ui().text, numberOfLines: 1 }}>
            {item.name}
          </Text>
        </View>
        <Cell width={64} align="right" text={String(item.pid)} muted />
        <Cell width={84} text={item.status} />
        <Cell width={0} text={item.user || "—"} muted />
        <Cell width={62} align="right" text={percent(item.cpu, 1)} />
        <Cell width={84} align="right" text={bytes(item.mem)} />
        <Cell width={84} align="right" text={bytes(item.virt)} muted />
        <Cell width={74} align="right" text={bytes(item.disk_read + item.disk_write)} muted />
        <Cell width={52} align="right" text={percent(item.gpu)} muted />
        <Cell width={64} align="right" text={String(item.threads)} muted />
        <Cell width={64} align="right" text={String(item.handles)} muted />
        <Cell width={84} align="right" text={startMoment(item.start_time)} muted />
      </View>
    );
  };

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading
        title="Details"
        subtitle={`${rows().length} processes`}
      >
        <ToolButton
          label="End task"
          glyph={GLYPH.close}
          disabled={!chosen()}
          onPress={() => chosen() && act(Actions.terminate(chosen()!.pid))}
        />
      </PageHeading>
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 12, gap: 12 }}>
        <TableFrame>
          <TableHead
            columns={COLUMNS}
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
            empty={<Empty text="No processes match the search" />}
          >
            {(item) => row(item())}
          </List>
        </TableFrame>
        {chosen() ? (
          <Card style={{ flexShrink: 0 }}>
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 14 }}>
              <Field label="Name" value={chosen()!.name} />
              <Field label="PID" value={String(chosen()!.pid)} />
              <Field label="User" value={chosen()!.user || "—"} />
              <Field label="Status" value={chosen()!.status} />
              <Field label="CPU" value={percent(chosen()!.cpu, 1)} />
              <Field label="Memory" value={bytes(chosen()!.mem)} />
              <Field label="Threads" value={String(chosen()!.threads)} />
              <Field label="Handles" value={String(chosen()!.handles)} />
              <Field label="Executable" value={chosen()!.exe || "—"} />
              <Field label="Command line" value={chosen()!.cmd || "—"} />
            </View>
          </Card>
        ) : null}
      </View>
    </View>
  );
}
