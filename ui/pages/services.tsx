// Services: the installed services with their state, and the controls the
// Windows 11 context menu offers (start, stop, open Services, go to details).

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
  ToolButton,
  type Column,
} from "../components";
import { act, searchQuery, services } from "../lib/state";
import { ui } from "../lib/theme";
import type { ServiceItem } from "../lib/types";
import { t, tr } from "../lib/i18n";

const COLUMNS: Column[] = [
  { key: "name", label: t("Name"), width: 0 },
  { key: "pid", label: t("PID"), width: 72, align: "right" },
  { key: "description", label: t("Description"), width: 0 },
  { key: "status", label: t("Status"), width: 100 },
  { key: "group", label: t("Group"), width: 140 },
];

const sortBy = signal("name");
const descending = signal(false);
const selected = signal("");

function menuFor(service: ServiceItem): MenuItem[] {
  const items: MenuItem[] = [];
  items.push({
    label: t("Start"),
    disabled: service.running,
    onSelect: () =>
      act(Actions.serviceControl(service.name, true), tr("%{0} started", service.display)),
  });
  items.push({
    label: t("Stop"),
    disabled: !service.running,
    onSelect: () =>
      act(Actions.serviceControl(service.name, false), tr("%{0} stopped", service.display)),
  });
  items.push({
    label: t("Restart"),
    disabled: !service.running,
    onSelect: () => {
      if (act(Actions.serviceControl(service.name, false))) {
        act(Actions.serviceControl(service.name, true), tr("%{0} restarted", service.display));
      }
    },
  });
  items.push({ type: "separator" });
  items.push({
    label: t("Open Services"),
    onSelect: () => act(Actions.runTask("services.msc")),
  });
  items.push({ type: "separator" });
  items.push({
    label: t("Search online"),
    onSelect: () => act(Actions.searchOnline(service.display)),
  });
  items.push({
    label: t("Copy name"),
    onSelect: () => void Clipboard.writeText(service.display),
  });
  return items;
}

export function ServicesPage() {
  const rows = computed(() => {
    const query = searchQuery().trim().toLowerCase();
    const list = services().filter(
      (service) =>
        !query ||
        service.name.toLowerCase().includes(query) ||
        service.display.toLowerCase().includes(query) ||
        service.description.toLowerCase().includes(query),
    );
    const key = sortBy();
    const desc = descending();
    return [...list].sort((a, b) => {
      const aValue = key === "status" ? a.status : key === "pid" ? a.pid : a.name;
      const bValue = key === "status" ? b.status : key === "pid" ? b.pid : b.name;
      if (typeof aValue === "number" && typeof bValue === "number") {
        return desc ? bValue - aValue : aValue - bValue;
      }
      const diff = String(aValue).localeCompare(String(bValue));
      return desc ? -diff : diff;
    });
  });
  const running = computed(() => services().filter((service) => service.running).length);

  const row = (service: ServiceItem) => {
    const active = selected() === service.name;
    return (
      <View
        onPress={() => selected.set(service.name)}
        onContextMenu={(event) => popupMenu(event, menuFor(service))}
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
        <Cell width={0} text={service.name} strong />
        <Cell width={72} align="right" text={String(service.pid || 0)} muted />
        <Cell width={0} text={service.description || service.display} muted />
        <Cell width={100} text={service.status} />
        <Cell width={140} text={service.group || "—"} muted />
      </View>
    );
  };

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading
        title={t("Services")}
        subtitle={tr("%{0} services", services().length)}
      >
        <ToolButton
          label={t("Open Services")}
          onPress={() => act(Actions.runTask("services.msc"))}
        />
      </PageHeading>
      <View style={{ flex: 1, paddingLeft: 20, paddingRight: 20, paddingBottom: 16 }}>
        <TableFrame>
          <TableHead
            columns={COLUMNS}
            sort={sortBy()}
            descending={descending()}
            onSort={(key) => {
              if (sortBy() === key) descending.set(!descending());
              else {
                sortBy.set(key);
                descending.set(false);
              }
            }}
          />
          <List
            each={rows()}
            keyExtractor={(service) => service.name}
            style={{ flex: 1 }}
            empty={<Empty text={t("No services match the search")} />}
          >
            {(service) => row(service())}
          </List>
        </TableFrame>
      </View>
    </View>
  );
}
