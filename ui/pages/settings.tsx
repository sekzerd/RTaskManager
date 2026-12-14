// Settings: the few switches that change how the app behaves, stored with
// nsh's own storage so they survive a restart.

import { appInfo, setColorScheme, signal, Storage, Text, View } from "nsh";
import type { JSX } from "nsh";
import { Card, Icon, GLYPH, PageHeading } from "../components";
import type { PageId } from "../lib/nav";
import { act, monitor } from "../lib/state";
import { ui } from "../lib/theme";
import { Actions } from "rtaskmanager-native";

export interface AppSettings {
  appearance: "system" | "light" | "dark";
  startPage: PageId;
  interval: number;
  replaceTaskManager: boolean;
}

const DEFAULTS: AppSettings = {
  appearance: "system",
  startPage: "processes",
  interval: 1000,
  replaceTaskManager: false,
};

const KEY = "settings";

export const settings = signal<AppSettings>(DEFAULTS);

void Storage.getItem(KEY)
  .then((raw) => {
    if (!raw) return;
    settings.set({ ...DEFAULTS, ...(JSON.parse(raw) as Partial<AppSettings>) });
    apply();
  })
  .catch(() => undefined);

function apply() {
  const current = settings();
  monitor.setInterval(current.interval);
  setColorScheme(
    current.appearance === "dark"
      ? "dark"
      : current.appearance === "light"
        ? "light"
        : "system",
  );
}

function update(patch: Partial<AppSettings>) {
  settings.set({ ...settings(), ...patch });
  apply();
  void Storage.setItem(KEY, JSON.stringify(settings())).catch(() => undefined);
}

/** A row: a label, a caption and the control on the right. */
function Row(props: {
  label: string;
  caption?: string;
  children: JSX.Element;
}) {
  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        minHeight: 48,
        gap: 16,
        paddingTop: 6,
        paddingBottom: 6,
        borderBottomWidth: 1,
        borderColor: ui().border,
      }}
    >
      <View style={{ flex: 1, gap: 2 }}>
        <Text style={{ fontSize: 13, color: ui().text }}>{props.label}</Text>
        {props.caption ? (
          <Text style={{ fontSize: 11, color: ui().muted, numberOfLines: 2 }}>
            {props.caption}
          </Text>
        ) : null}
      </View>
      <View style={{ width: 232, alignItems: "flex-end" }}>{props.children}</View>
    </View>
  );
}

function Segmented<T extends string | number>(props: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <View
      style={{
        flexDirection: "row",
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 5,
        overflow: "hidden",
      }}
    >
      {props.options.map((option) => {
        const active = props.value === option.value;
        return (
          <View
            role="radio"
            accessibilityState={{ checked: active }}
            onPress={() => props.onChange(option.value)}
            style={{
              height: 32,
              paddingLeft: 12,
              paddingRight: 12,
              alignItems: "center",
              justifyContent: "center",
              backgroundColor: active ? ui().accent : ui().page,
            }}
            hoverStyle={{ backgroundColor: active ? ui().accent : ui().hover }}
          >
            <Text
              style={{
                fontSize: 12,
                color: active ? ui().accentText : ui().text,
              }}
            >
              {option.label}
            </Text>
          </View>
        );
      })}
    </View>
  );
}

function Toggle(props: { value: boolean; onChange: (value: boolean) => void }) {
  return (
    <View
      role="switch"
      accessibilityState={{ checked: props.value }}
      onPress={() => props.onChange(!props.value)}
      style={{
        width: 44,
        height: 24,
        borderRadius: 12,
        padding: 2,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: props.value ? "flex-end" : "flex-start",
        backgroundColor: props.value ? ui().accent : ui().border,
      }}
    >
      <View
        style={{
          width: 20,
          height: 20,
          borderRadius: 10,
          backgroundColor: props.value ? ui().accentText : ui().page,
        }}
      />
    </View>
  );
}

const PAGES: { value: PageId; label: string }[] = [
  { value: "processes", label: "Processes" },
  { value: "performance", label: "Performance" },
  { value: "details", label: "Details" },
  { value: "apphistory", label: "App history" },
];

export function SettingsPage() {
  const info = appInfo();
  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading title="Settings" />
      <View
        style={{
          flex: 1,
          paddingLeft: 20,
          paddingRight: 20,
          paddingBottom: 20,
          gap: 12,
        }}
      >
        <Card title="Appearance">
          <Row label="Theme" caption="Follow Windows, or force one appearance.">
            <Segmented<AppSettings["appearance"]>
              value={settings().appearance}
              onChange={(appearance) => update({ appearance })}
              options={[
                { value: "system", label: "System" },
                { value: "light", label: "Light" },
                { value: "dark", label: "Dark" },
              ]}
            />
          </Row>
          <Row label="Start page" caption="The page the window opens on.">
            <Segmented<PageId>
              value={settings().startPage}
              onChange={(startPage) => update({ startPage })}
              options={PAGES}
            />
          </Row>
        </Card>
        <Card title="Behavior">
          <Row
            label="Refresh rate"
            caption="How often the sampler takes a new sample."
          >
            <Segmented<number>
              value={settings().interval}
              onChange={(interval) => update({ interval })}
              options={[
                { value: 1000, label: "1 s" },
                { value: 2000, label: "2 s" },
                { value: 5000, label: "5 s" },
              ]}
            />
          </Row>
          <Row
            label="Replace Task Manager"
            caption="Point taskmgr.exe at this app (needs an elevated run)."
          >
            <Toggle
              value={settings().replaceTaskManager}
              onChange={(replace) => {
                if (act(Actions.setTaskManagerReplaced(replace))) {
                  update({ replaceTaskManager: replace });
                }
              }}
            />
          </Row>
        </Card>
        <Card title="About">
          <Row
            label="Version"
            caption={`${info.name ?? "RTaskManager"} ${info.version ?? ""}`}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
              <Icon glyph={GLYPH.info} size={14} color={ui().muted} />
              <Text style={{ fontSize: 12, color: ui().muted }}>
                {info.development ? "development build" : "release build"}
              </Text>
            </View>
          </Row>
          <Row label="Releases" caption="Download page of the project.">
            <View
              role="button"
              onPress={() =>
                act(
                  Actions.openUrl(
                    "https://github.com/sekzerd/RTaskManager/releases/latest",
                  ),
                )
              }
              style={{
                height: 32,
                paddingLeft: 12,
                paddingRight: 12,
                borderRadius: 5,
                borderWidth: 1,
                borderColor: ui().border,
                alignItems: "center",
                justifyContent: "center",
              }}
              hoverStyle={{ backgroundColor: ui().hover }}
            >
              <Text style={{ fontSize: 12, color: ui().text }}>Open GitHub</Text>
            </View>
          </Row>
        </Card>
      </View>
    </View>
  );
}
