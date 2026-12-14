// Users: the WTS sessions on this machine, each with the processes signed in
// to it, and the disconnect / sign-off menu Windows shows on Users.

import { Clipboard, computed, List, signal, Text, View } from "nsh";
import type { MenuItem } from "nsh/desktop";
import { Actions } from "rtaskmanager-native";
import {
  Cell,
  Empty,
  PageHeading,
  popupMenu,
  TableFrame,
  TableHead,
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

const COLUMNS: Column[] = [
  { key: "user", label: t("User"), width: 0 },
  { key: "id", label: t("Session"), width: 60, align: "right" },
  { key: "status", label: t("Status"), width: 120 },
  { key: "client", label: t("Client"), width: 0 },
  { key: "cpu", label: t("CPU"), width: 74, align: "right" },
  { key: "mem", label: t("Memory"), width: 92, align: "right" },
  { key: "disk", label: t("Disk"), width: 90, align: "right" },
];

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

  const row = (item: UserRow) => {
    return (
      <View
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          height: 40,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: 12,
          paddingRight: 12,
          backgroundColor: ui().page,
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
          <View
            style={{
              width: 24,
              height: 24,
              borderRadius: 12,
              backgroundColor: ui().accent,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(11), color: ui().accentText, fontWeight: "600" }}>
              {(item.user[0] ?? "?").toUpperCase()}
            </Text>
          </View>
          <View style={{ gap: 1 }}>
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().text, numberOfLines: 1 }}>
              {item.user}
            </Text>
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted }}>
              {tr("%{0} processes", item.processes)}
            </Text>
          </View>
        </View>
        <Cell width={60} align="right" text={String(item.session)} muted />
        <Cell width={120} text={item.state} />
        <Cell width={0} text={item.client} muted />
        <Cell width={74} align="right" text={percent(item.cpu, 1)} />
        <Cell width={92} align="right" text={bytes(item.mem)} />
        <Cell width={90} align="right" text={bytes(item.disk)} muted />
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
        <TableFrame>
          <TableHead columns={COLUMNS} />
          <List
            each={rows()}
            keyExtractor={(item) => item.key}
            style={{ flex: 1 }}
            empty={<Empty text={t("No sessions")} />}
          >
            {(item) => row(item())}
          </List>
        </TableFrame>
      </View>
    </View>
  );
}
