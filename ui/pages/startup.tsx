// Startup apps: the registry Run entries Explorer starts with Windows, with
// the enable/disable switch Task Manager offers (written through
// StartupApproved, never by moving the value out of Run).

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
import { act, searchQuery, startup } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import type { StartupItem } from "../lib/types";
import { t, tr } from "../lib/i18n";

const COLUMNS: Column[] = [
  { key: "name", label: t("Name"), width: 0 },
  { key: "publisher", label: t("Publisher"), width: 0 },
  { key: "status", label: t("Status"), width: 110 },
  { key: "impact", label: t("Startup impact"), width: 130, align: "right" },
];

const selected = signal("");

function toggle(item: StartupItem, enabled: boolean) {
  act(
    Actions.setStartup(enabled, JSON.stringify(item)),
    enabled
      ? `${t("Enabled")}: ${item.name}`
      : `${t("Disabled")}: ${item.name}`,
  );
}

function menuFor(item: StartupItem): MenuItem[] {
  return [
    {
      label: item.enabled ? "Disable" : "Enable",
      onSelect: () => toggle(item, !item.enabled),
    },
    { type: "separator" },
    {
      label: t("Open file location"),
      disabled: !item.command,
      onSelect: () => {
        const exe = Actions.exeFromCommand(item.command);
        if (exe) act(Actions.openLocation(exe));
      },
    },
    {
      label: t("Search online"),
      onSelect: () => act(Actions.searchOnline(item.name)),
    },
    {
      label: t("Properties"),
      disabled: !item.command,
      onSelect: () => {
        const exe = Actions.exeFromCommand(item.command);
        if (exe) act(Actions.properties(exe));
      },
    },
    { type: "separator" },
    {
      label: t("Copy command"),
      onSelect: () => void Clipboard.writeText(item.command),
    },
  ];
}

export function StartupPage() {
  const rows = computed(() => {
    const query = searchQuery().trim().toLowerCase();
    return startup().filter(
      (item) =>
        !query ||
        item.name.toLowerCase().includes(query) ||
        item.publisher.toLowerCase().includes(query) ||
        item.command.toLowerCase().includes(query),
    );
  });
  const enabled = computed(() => startup().filter((item) => item.enabled).length);

  const row = (item: StartupItem) => {
    const active = selected() === item.command;
    return (
      <View
        onPress={() => selected.set(item.command)}
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          height: 40,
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
          <ProcIcon exe={Actions.exeFromCommand(item.command)} name={item.name} />
          <Text
            style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
              fontSize: fs(13),
              color: ui().text,
              numberOfLines: 1,
              textOverflow: "ellipsis",
              flexShrink: 1,
            }}
          >
            {item.name}
          </Text>
        </View>
        <Cell width={0} text={item.publisher || "—"} muted />
        <View
          style={{
            width: 110,
            flexDirection: "row",
            alignItems: "center",
            gap: 6,
          }}
        >
          <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: item.enabled ? ui().text : ui().muted }}>
            {item.enabled ? "Enabled" : "Disabled"}
          </Text>
        </View>
        <Cell width={130} align="right" text={item.impact ? tr(item.impact) : "—"} muted />
      </View>
    );
  };

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading
        title={t("Startup apps")}
        subtitle={tr("%{0} apps", startup().length)}
      />
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame>
          <TableHead columns={COLUMNS} />
          <List
            each={rows()}
            keyExtractor={(item) => item.command + item.name}
            style={{ flex: 1 }}
            empty={<Empty text={t("No startup apps match the search")} />}
          >
            {(item) => row(item())}
          </List>
        </TableFrame>
      </View>
    </View>
  );
}
