// App history: what Windows' SRUM store says each app used over the last
// day, week or month. The Rust side queries it on its own thread, so this
// page only switches the range and reads the cache.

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
import { cpuTime, bytes } from "../lib/format";
import { act, history, searchQuery } from "../lib/state";
import { bodyWeight, fs, tracking, ui, uiFont } from "../lib/theme";
import type { AppEntry } from "../lib/types";
import { t, tr } from "../lib/i18n";

const COLUMNS: Column[] = [
  { key: "name", label: t("Name"), width: 0 },
  { key: "cpu", label: t("CPU time"), width: 120, align: "right" },
  { key: "net", label: t("Network"), width: 120, align: "right" },
  { key: "metered", label: t("Metered network"), width: 130, align: "right" },
];

const RANGES: { id: string; label: string }[] = [
  { id: "day", label: t("Last 24 hours") },
  { id: "week", label: t("Last 7 days") },
  { id: "month", label: t("Last 30 days") },
];

const selected = signal("");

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

  const row = (entry: AppEntry) => {
    const active = selected() === entry.name;
    return (
      <View
        onPress={() => selected.set(entry.name)}
        onContextMenu={(event) => popupMenu(event, menuFor(entry))}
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
          <ProcIcon exe={entry.name} name={entry.name} />
          <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().text, numberOfLines: 1 }}>
            {entry.name}
          </Text>
        </View>
        <Cell width={120} align="right" text={cpuTime(entry.cpu_seconds)} />
        <Cell width={120} align="right" text={bytes(entry.network_bytes)} />
        <Cell
          width={130}
          align="right"
          text={entry.metered_bytes ? bytes(entry.metered_bytes) : "—"}
          muted
        />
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
          {RANGES.map((range) => {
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
        <TableFrame>
          <TableHead columns={COLUMNS} />
          <List
            each={rows()}
            keyExtractor={(entry) => entry.name}
            style={{ flex: 1 }}
            empty={<Empty text={t("Nothing recorded for this range")} />}
          >
            {(entry) => row(entry())}
          </List>
        </TableFrame>
      </View>
    </View>
  );
}
