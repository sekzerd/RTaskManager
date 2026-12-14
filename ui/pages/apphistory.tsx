// App history: what Windows' SRUM store says each app used over the last
// day, week or month. The Rust side queries it on its own thread, so this
// page only switches the range and reads the cache.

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
import { cpuTime, bytes } from "../lib/format";
import { act, history, searchQuery } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import type { AppEntry } from "../lib/types";
import { t, tr } from "../lib/i18n";

function columns(): Column[] {
  return [
    { key: "name", label: t("Name"), width: 0, minWidth: 160, maxWidth: 320 },
    { key: "cpu", label: t("CPU time"), width: 120, align: "right" },
    { key: "net", label: t("Network"), width: 120, align: "right" },
    { key: "metered", label: t("Metered network"), width: 130, align: "right" },
  ];
}

function ranges(): { id: string; label: string }[] {
  return [
    { id: "day", label: t("Last 24 hours") },
    { id: "week", label: t("Last 7 days") },
    { id: "month", label: t("Last 30 days") },
  ];
}

const selected = signal("");
/** The table viewport's inner width, measured by TableFrame. */
const frameWidth = signal(0);
const columnLayout = createColumnLayout("apphistory", columns);

function menuFor(entry: AppEntry): MenuItem[] {
  return [
    {
      label: t("Search online"),
      onSelect: () => act(Actions.searchOnline(entry.name)),
    },
    {
      label: t("Copy name"),
      onSelect: () => void Clipboard.writeText(entry.name),
    },
  ];
}

export function AppHistoryPage(props: {
  range: string;
  onRange: (range: string) => void;
}) {
  const rows = computed(() => {
    const query = searchQuery().trim().toLowerCase();
    return history()
      .filter((entry) => !query || entry.name.toLowerCase().includes(query))
      .sort((a, b) => b.cpu_seconds - a.cpu_seconds);
  });

  const layout = computed(() => {
    const inner = frameWidth() || windowSize().width - 98;
    return columnLayout.layout(Math.max(0, inner) - ROW_PADDING * 2);
  });

  const row = (entry: AppEntry, cols: () => Column[]) => {
    const active = selected() === entry.name;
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
              <ProcIcon exe={entry.name} name={entry.name} />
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
                {entry.name}
              </Text>
            </View>
          );
        case "cpu":
          return <Cell width={col.width} align="right" text={cpuTime(entry.cpu_seconds)} />;
        case "net":
          return <Cell width={col.width} align="right" text={bytes(entry.network_bytes)} />;
        case "metered":
          return (
            <Cell
              width={col.width}
              align="right"
              text={entry.metered_bytes ? bytes(entry.metered_bytes) : "—"}
              muted
            />
          );
        default:
          return null;
      }
    };
    return (
      <View
        onPress={() => selected.set(entry.name)}
        onContextMenu={(event) => popupMenu(event, menuFor(entry))}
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
        title={t("App history")}
        subtitle={tr("%{0} apps", history().length)}
      >
        <View
          style={{
            flexDirection: "row",
            borderWidth: 1,
            borderColor: ui().border,
            borderRadius: 5,
            overflow: "hidden",
          }}
        >
          {ranges().map((range) => {
            const active = props.range === range.id;
            return (
              <View
                role="tab"
                accessibilityState={{ selected: active }}
                onPress={() => props.onRange(range.id)}
                style={{
                  height: 30,
                  paddingLeft: 12,
                  paddingRight: 12,
                  alignItems: "center",
                  justifyContent: "center",
                  backgroundColor: active ? ui().accent : "transparent",
                }}
                hoverStyle={{
                  backgroundColor: active ? ui().accent : ui().hover,
                }}
              >
                <Text
                  style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
                    fontSize: fs(12),
                    color: active ? ui().accentText : ui().text,
                  }}
                >
                  {range.label}
                </Text>
              </View>
            );
          })}
        </View>
      </PageHeading>
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame onLayout={(event) => frameWidth.set(event.bounds.size.width - 2)}>
          <Scroll
            horizontal
            testID="apphistory-scroll"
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
              keyExtractor={(entry) => entry.name}
              style={{ flex: 1 }}
              empty={<Empty text={t("Nothing recorded for this range")} />}
            >
              {(entry) => row(entry(), layout)}
            </List>
          </Scroll>
        </TableFrame>
      </View>
    </View>
  );
}
