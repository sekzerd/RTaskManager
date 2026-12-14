// Connections: the TCP/UDP endpoints the process table owns, with the row
// menu Windows 11 shows on the Connections tab.

import { Clipboard, computed, List, signal, Text, View } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Cell,
  Empty,
  PageHeading,
  popupMenu,
  ProcIcon,
  TableFrame,
  TableHead,
  type Column,
} from "../components";
import { openDetails } from "../lib/nav";
import { act, connections, searchQuery, snapshot } from "../lib/state";
import { ui } from "../lib/theme";
import type { ConnInfo } from "../lib/types";

const COLUMNS: Column[] = [
  { key: "name", label: "Name", width: 0 },
  { key: "pid", label: "PID", width: 72, align: "right" },
  { key: "protocol", label: "Protocol", width: 84 },
  { key: "local", label: "Local address", width: 0 },
  { key: "remote", label: "Remote address", width: 0 },
  { key: "state", label: "State", width: 110 },
];

const selected = signal("");

function processName(pid: number): string {
  return snapshot().procs.find((row) => row.pid === pid)?.name ?? "";
}

function processExe(pid: number): string {
  return snapshot().procs.find((row) => row.pid === pid)?.exe ?? "";
}

function menuFor(conn: ConnInfo, goDetails: (pid: number) => void): MenuItem[] {
  const exe = processExe(conn.pid);
  return [
    {
      label: "End task",
      onSelect: () => act(Actions.terminate(conn.pid)),
    },
    {
      label: "Go to details",
      onSelect: () => goDetails(conn.pid),
    },
    {
      label: "Open file location",
      disabled: !exe,
      onSelect: () => act(Actions.openLocation(exe)),
    },
    { type: "separator" },
    {
      label: "Copy remote address",
      onSelect: () => void Clipboard.writeText(conn.remote),
    },
    {
      label: "Copy local address",
      onSelect: () => void Clipboard.writeText(conn.local),
    },
    {
      label: "Search online",
      onSelect: () => act(Actions.searchOnline(`${processName(conn.pid)} port`)),
    },
  ];
}

export function ConnectionsPage() {
  const rows = computed(() => {
    const query = searchQuery().trim().toLowerCase();
    return connections()
      .filter((conn) => {
        if (!query) return true;
        const name = processName(conn.pid).toLowerCase();
        return (
          name.includes(query) ||
          conn.local.toLowerCase().includes(query) ||
          conn.remote.toLowerCase().includes(query) ||
          String(conn.pid) === query
        );
      })
      .sort((a, b) => processName(a.pid).localeCompare(processName(b.pid)));
  });

  const row = (conn: ConnInfo) => {
    const key = `${conn.protocol}:${conn.local}:${conn.remote}:${conn.pid}`;
    const active = selected() === key;
    return (
      <View
        onPress={() => selected.set(key)}
        onContextMenu={(event) => popupMenu(event, menuFor(conn, openDetails))}
        style={{
          height: 34,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: 12,
          paddingRight: 12,
          backgroundColor: active ? ui().selected : ui().page,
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
            gap: 8,
          }}
        >
          <ProcIcon exe={processExe(conn.pid)} name={processName(conn.pid)} />
          <Text style={{ fontSize: 13, color: ui().text, numberOfLines: 1 }}>
            {processName(conn.pid) || `PID ${conn.pid}`}
          </Text>
        </View>
        <Cell width={72} align="right" text={String(conn.pid)} muted />
        <Cell width={84} text={conn.protocol} />
        <Cell width={0} text={conn.local} muted />
        <Cell width={0} text={conn.remote || "*"} muted />
        <Cell width={110} text={conn.state} />
      </View>
    );
  };

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading
        title="Connections"
        subtitle={`${connections().length} endpoints`}
      />
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame>
          <TableHead columns={COLUMNS} />
          <List
            each={rows()}
            keyExtractor={(conn) => `${conn.protocol}:${conn.local}:${conn.remote}:${conn.pid}`}
            style={{ flex: 1 }}
            empty={<Empty text="No connections match the search" />}
          >
            {(conn) => row(conn())}
          </List>
        </TableFrame>
      </View>
    </View>
  );
}
