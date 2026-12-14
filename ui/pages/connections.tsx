// Connections: the TCP/UDP endpoints the process table owns, with the row
// menu Windows 11 shows on the Connections tab.

import { Clipboard, computed, List, Scroll, signal, Text, View, windowSize } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Cell,
  CellSlot,
  createColumnLayout,
  Empty,
  PageHeading,
  popupMenu,
  ProcIcon,
  ROW_PADDING,
  TableFrame,
  TableHead,
  tableRowWidth,
  type Column,
} from "../components";
import { openDetails } from "../lib/nav";
import { act, connections, searchQuery, snapshot } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import type { ConnInfo } from "../lib/types";
import { t, tr } from "../lib/i18n";

function columns(): Column[] {
  return [
    { key: "name", label: t("Name"), width: 0, minWidth: 160, maxWidth: 280 },
    { key: "pid", label: t("PID"), width: 72, align: "right" },
    { key: "protocol", label: t("Protocol"), width: 84 },
    { key: "local", label: t("Local address"), width: 0, minWidth: 160, maxWidth: 280 },
    { key: "remote", label: t("Remote address"), width: 0, minWidth: 160, maxWidth: 280 },
    { key: "state", label: t("Status"), width: 110 },
  ];
}

const selected = signal("");
/** The table viewport's inner width, measured by TableFrame. */
const frameWidth = signal(0);
const columnLayout = createColumnLayout("connections", columns);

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
      label: t("End task"),
      onSelect: () => act(Actions.terminate(conn.pid)),
    },
    {
      label: t("Go to details"),
      onSelect: () => goDetails(conn.pid),
    },
    {
      label: t("Open file location"),
      disabled: !exe,
      onSelect: () => act(Actions.openLocation(exe)),
    },
    { type: "separator" },
    {
      label: t("Copy remote address"),
      onSelect: () => void Clipboard.writeText(conn.remote),
    },
    {
      label: t("Copy local address"),
      onSelect: () => void Clipboard.writeText(conn.local),
    },
    {
      label: t("Search online"),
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
  const layout = computed(() => {
    const inner = frameWidth() || windowSize().width - 98;
    return columnLayout.layout(Math.max(0, inner) - ROW_PADDING * 2);
  });

  const row = (conn: ConnInfo, cols: () => Column[]) => {
    const key = `${conn.protocol}:${conn.local}:${conn.remote}:${conn.pid}`;
    const active = selected() === key;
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
                gap: 8,
                overflow: "hidden",
              }}
            >
              <ProcIcon exe={processExe(conn.pid)} name={processName(conn.pid)} />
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
                {processName(conn.pid) || tr("PID %{0}", conn.pid)}
              </Text>
            </View>
          );
        case "pid":
          return <Cell width={col.width} align="right" text={String(conn.pid)} muted />;
        case "protocol":
          return <Cell width={col.width} text={conn.protocol} />;
        case "local":
          return <Cell width={col.width} text={conn.local} muted />;
        case "remote":
          return <Cell width={col.width} text={conn.remote || "*"} muted />;
        case "state":
          return <Cell width={col.width} text={conn.state} />;
        default:
          return null;
      }
    };
    return (
      <View
        onPress={() => selected.set(key)}
        onContextMenu={(event) => popupMenu(event, menuFor(conn, openDetails))}
        style={{
          width: tableRowWidth(cols()),
          height: 34,
          flexShrink: 0,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: ROW_PADDING,
          paddingRight: ROW_PADDING,
          backgroundColor: active ? ui().selected : ui().page,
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
        title={t("Connections")}
        subtitle={tr("%{0} endpoints", connections().length)}
      />
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame onLayout={(event) => frameWidth.set(event.bounds.size.width - 2)}>
          <Scroll
            horizontal
            testID="connections-scroll"
            style={{ flex: 1 }}
            contentStyle={{
              flexDirection: "column",
              width: tableRowWidth(layout()),
              flexGrow: 1,
            }}
          >
            <TableHead columns={layout()} controller={columnLayout} />
            <List
              each={rows()}
              keyExtractor={(conn) => `${conn.protocol}:${conn.local}:${conn.remote}:${conn.pid}`}
              style={{ flex: 1 }}
              empty={<Empty text={t("No connections match the search")} />}
            >
              {(conn) => row(conn(), layout)}
            </List>
          </Scroll>
        </TableFrame>
      </View>
    </View>
  );
}
