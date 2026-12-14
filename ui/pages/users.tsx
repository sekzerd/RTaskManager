// Users: the WTS sessions on this machine, each with the processes signed in
// to it, and the disconnect / sign-off menu Windows shows on Users.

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
  ROW_PADDING,
  TableFrame,
  TableHead,
  tableRowWidth,
  type Column,
} from "../components";
import { bytes, percent } from "../lib/format";
import { act, searchQuery, sessions, snapshot } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import { t, tr } from "../lib/i18n";

interface UserRow {
  key: string;
  user: string;
  session: number;
  client: string;
  state: string;
  cpu: number;
  mem: number;
  disk: number;
  processes: number;
  own: boolean;
}

function columns(): Column[] {
  return [
    { key: "user", label: t("User"), width: 0, minWidth: 180, maxWidth: 320 },
    { key: "id", label: t("Session"), width: 60, align: "right" },
    { key: "status", label: t("Status"), width: 120 },
    { key: "client", label: t("Client"), width: 0, minWidth: 140, maxWidth: 260 },
    { key: "cpu", label: t("CPU"), width: 74, align: "right" },
    { key: "mem", label: t("Memory"), width: 92, align: "right" },
    { key: "disk", label: t("Disk"), width: 90, align: "right" },
  ];
}

/** The table viewport's inner width, measured by TableFrame. */
const frameWidth = signal(0);
const columnLayout = createColumnLayout("users", columns);

function menuFor(row: UserRow): MenuItem[] {
  return [
    {
      label: t("Disconnect"),
      disabled: row.own,
      onSelect: () =>
        act(Actions.disconnectSession(row.session), tr("Disconnected %{0}", row.user)),
    },
    {
      label: t("Sign off"),
      disabled: row.own,
      onSelect: () => act(Actions.logoffSession(row.session), tr("Signed off %{0}", row.user)),
    },
    { type: "separator" },
    {
      label: t("Copy user name"),
      onSelect: () => void Clipboard.writeText(row.user),
    },
  ];
}

export function UsersPage() {
  const rows = computed<UserRow[]>(() => {
    const snap = snapshot();
    const own = Actions.currentSessionId();
    const query = searchQuery().trim().toLowerCase();
    return sessions()
      .filter((session) => !query || session.user.toLowerCase().includes(query))
      .map((session) => {
        const members = snap.procs.filter((row) => row.user === session.user);
        return {
          key: `${session.id}:${session.user}`,
          user: session.user || t("(no user)"),
          session: session.id,
          client: session.client || "—",
          state: session.state,
          cpu: members.reduce((sum, row) => sum + row.cpu, 0),
          mem: members.reduce((sum, row) => sum + row.mem, 0),
          disk: members.reduce(
            (sum, row) => sum + row.disk_read + row.disk_write,
            0,
          ),
          processes: members.length,
          own: session.id === own,
        };
      })
      .sort((a, b) => b.cpu - a.cpu);
  });

  const layout = computed(() => {
    const inner = frameWidth() || windowSize().width - 98;
    return columnLayout.layout(Math.max(0, inner) - ROW_PADDING * 2);
  });

  const row = (item: UserRow, cols: () => Column[]) => {
    const cell = (col: Column) => {
      switch (col.key) {
        case "user":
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
              <View
                style={{
                  width: 24,
                  height: 24,
                  borderRadius: 12,
                  backgroundColor: ui().accent,
                  alignItems: "center",
                  justifyContent: "center",
                  flexShrink: 0,
                }}
              >
                <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(11), color: ui().accentText, fontWeight: "600" }}>
                  {(item.user[0] ?? "?").toUpperCase()}
                </Text>
              </View>
              <View style={{ gap: 1, flexShrink: 1, minWidth: 0 }}>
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
                  {item.user}
                </Text>
                <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted, numberOfLines: 1, textOverflow: "ellipsis", flexShrink: 1, minWidth: 0 }}>
                  {tr("%{0} processes", item.processes)}
                </Text>
              </View>
            </View>
          );
        case "id":
          return <Cell width={col.width} align="right" text={String(item.session)} muted />;
        case "status":
          return <Cell width={col.width} text={item.state} />;
        case "client":
          return <Cell width={col.width} text={item.client} muted />;
        case "cpu":
          return <Cell width={col.width} align="right" text={percent(item.cpu, 1)} />;
        case "mem":
          return <Cell width={col.width} align="right" text={bytes(item.mem)} />;
        case "disk":
          return <Cell width={col.width} align="right" text={bytes(item.disk)} muted />;
        default:
          return null;
      }
    };
    return (
      <View
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          width: tableRowWidth(cols()),
          height: 40,
          flexShrink: 0,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: ROW_PADDING,
          paddingRight: ROW_PADDING,
          backgroundColor: ui().page,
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
        title={t("Users")}
        subtitle={tr("%{0} sessions", rows().length)}
      />
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame onLayout={(event) => frameWidth.set(event.bounds.size.width - 2)}>
          <Scroll
            horizontal
            testID="users-scroll"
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
              keyExtractor={(item) => item.key}
              style={{ flex: 1 }}
              empty={<Empty text={t("No sessions")} />}
            >
              {(item) => row(item(), layout)}
            </List>
          </Scroll>
        </TableFrame>
      </View>
    </View>
  );
}
