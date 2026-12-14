// Startup apps: the registry Run entries Explorer starts with Windows, with
// the enable/disable switch Task Manager offers (written through
// StartupApproved, never by moving the value out of Run).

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
import { act, searchQuery, startup } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import type { StartupItem } from "../lib/types";
import { t, tr } from "../lib/i18n";

function columns(): Column[] {
  return [
    { key: "name", label: t("Name"), width: 0, minWidth: 170, maxWidth: 320 },
    { key: "publisher", label: t("Publisher"), width: 0, minWidth: 140, maxWidth: 280 },
    { key: "status", label: t("Status"), width: 110 },
    { key: "impact", label: t("Startup impact"), width: 130, align: "right" },
  ];
}

const selected = signal("");
/** The table viewport's inner width, measured by TableFrame. */
const frameWidth = signal(0);
const columnLayout = createColumnLayout("startup", columns);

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

  const layout = computed(() => {
    const inner = frameWidth() || windowSize().width - 98;
    return columnLayout.layout(Math.max(0, inner) - ROW_PADDING * 2);
  });

  const row = (item: StartupItem, cols: () => Column[]) => {
    const active = selected() === item.command;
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
              <ProcIcon exe={Actions.exeFromCommand(item.command)} name={item.name} />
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
        case "publisher":
          return <Cell width={col.width} text={item.publisher || "—"} muted />;
        case "status":
          return (
            <View
              style={{
                width: col.width,
                flexShrink: 0,
                flexDirection: "row",
                alignItems: "center",
                gap: 6,
                paddingLeft: 4,
                paddingRight: 4,
                overflow: "hidden",
              }}
            >
              <Text
                style={{
                  fontFamily: uiFont(),
                  fontWeight: bodyWeight(),
                  letterSpacing: tracking(),
                  fontSize: fs(13),
                  color: item.enabled ? ui().text : ui().muted,
                  numberOfLines: 1,
                  textOverflow: "ellipsis",
                  flexShrink: 1,
                  minWidth: 0,
                }}
              >
                {item.enabled ? "Enabled" : "Disabled"}
              </Text>
            </View>
          );
        case "impact":
          return (
            <Cell
              width={col.width}
              align="right"
              text={item.impact ? tr(item.impact) : "—"}
              muted
            />
          );
        default:
          return null;
      }
    };
    return (
      <View
        onPress={() => selected.set(item.command)}
        onContextMenu={(event) => popupMenu(event, menuFor(item))}
        style={{
          width: tableRowWidth(cols()),
          height: 40,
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
        title={t("Startup apps")}
        subtitle={tr("%{0} apps", startup().length)}
      />
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame onLayout={(event) => frameWidth.set(event.bounds.size.width - 2)}>
          <Scroll
            horizontal
            testID="startup-scroll"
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
              keyExtractor={(item) => item.command + item.name}
              style={{ flex: 1 }}
              empty={<Empty text={t("No startup apps match the search")} />}
            >
              {(item) => row(item(), layout)}
            </List>
          </Scroll>
        </TableFrame>
      </View>
    </View>
  );
}
