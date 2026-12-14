// Settings: appearance, language, the sampler, the elevated readings and the
// updater. Everything here is stored with nsh's own storage and applied without
// a restart, except the two things Windows only decides at process start.

import { appInfo, colorScheme, locale, Scroll, setColorScheme, signal, Storage, Text, View } from "nsh";
import { Select } from "nsh/base";
import {
  checkForUpdate,
  downloadUpdate,
  installAndRestart,
  shellInfo,
} from "nsh/updater";
import { Actions } from "rtaskmanager-native";
import { Card, GLYPH, Icon, PageHeading } from "../components";
import { applyLocale, availableLanguages, languageName, t, tr, type Key } from "../lib/i18n";
import type { PageId } from "../lib/nav";
import { act, monitor } from "../lib/state";
import {
  bodyWeight,
  clampFontSize,
  fs,
  tracking,
  uiFont,
  FONT_BASE,
  FONT_MAX,
  FONT_MIN,
  FONT_WEIGHTS,
  FONT_WIDTHS,
  type FontWeightSetting,
  type FontWidth,
  isFontWeight,
  isFontWidth,
  isThemeColor,
  setFontFamily,
  setFontSize,
  setFontWeight,
  setFontWidth,
  setThemeColor,
  setAnimations,
  motion,
  THEME_COLORS,
  type ThemeColor,
  ui,
} from "../lib/theme";
import type { JSX } from "nsh";

export interface AppSettings {
  appearance: "system" | "light" | "dark";
  themeColor: ThemeColor;
  /** A system family name, or `""` for the app's own Segoe UI Variable. */
  fontFamily: string;
  /** Base body size in points, FONT_MIN..FONT_MAX. */
  fontSize: number;
  fontWeight: FontWeightSetting;
  fontWidth: FontWidth;
  startPage: PageId;
  interval: number;
  replaceTaskManager: boolean;
  /** A language tag, or `null` to follow Windows. */
  language: string | null;
  /** Fade hover and state changes, and animate movement. */
  animations: boolean;
}

const DEFAULTS: AppSettings = {
  appearance: "system",
  themeColor: "orange",
  fontFamily: "",
  fontSize: FONT_BASE,
  fontWeight: 400,
  fontWidth: "standard",
  startPage: "processes",
  interval: 1000,
  replaceTaskManager: false,
  language: null,
  animations: true,
};

const KEY = "settings";

export const settings = signal<AppSettings>(DEFAULTS);

/** Installed Windows families, read once from the native module. */
function loadSystemFonts(): string[] {
  try {
    const list = JSON.parse(Actions.systemFonts()) as unknown;
    return Array.isArray(list)
      ? list.filter((name): name is string => typeof name === "string")
      : [];
  } catch {
    return [];
  }
}
const SYSTEM_FONTS = loadSystemFonts();

void Storage.getItem(KEY)
  .then((raw) => {
    if (!raw) return;
    const stored = {
      ...DEFAULTS,
      ...(JSON.parse(raw) as Partial<AppSettings>),
    };
    // Unknown values from an older or edited file fall back to the defaults.
    if (!isThemeColor(stored.themeColor)) stored.themeColor = DEFAULTS.themeColor;
    if (typeof stored.fontFamily !== "string") stored.fontFamily = "";
    stored.fontSize = clampFontSize(stored.fontSize);
    if (!isFontWeight(stored.fontWeight)) stored.fontWeight = 400;
    if (!isFontWidth(stored.fontWidth)) stored.fontWidth = "standard";
    if (typeof stored.animations !== "boolean") stored.animations = true;
    settings.set(stored);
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
  setThemeColor(current.themeColor);
  setFontFamily(current.fontFamily);
  setFontSize(current.fontSize);
  setFontWeight(current.fontWeight);
  setFontWidth(current.fontWidth);
  applyLocale(current.language);
}

function update(patch: Partial<AppSettings>) {
  settings.set({ ...settings(), ...patch });
  apply();
  void Storage.setItem(KEY, JSON.stringify(settings())).catch(() => undefined);
}

/** The elevated readings and the logon task, as Windows answers them. */
const elevated = signal(Actions.isElevated());
const startsElevated = signal(Actions.startsElevated());

function refreshElevation() {
  elevated.set(Actions.isElevated());
  startsElevated.set(Actions.startsElevated());
}

/** The updater: nsh checks the manifest, downloads and swaps the app. */
type UpdatePhase =
  | "idle"
  | "checking"
  | "current"
  | "available"
  | "downloading"
  | "installing"
  | "error";
const updatePhase = signal<UpdatePhase>("idle");
const updateVersion = signal("");
const updateProgress = signal(0);
const updateError = signal("");
const updateInstallable = signal(true);

async function checkUpdates() {
  updatePhase.set("checking");
  updateError.set("");
  try {
    const update = await checkForUpdate({ locale: locale() });
    if (!update) {
      updatePhase.set("current");
      return;
    }
    updateVersion.set(update.version);
    updateInstallable.set(update.canInstall);
    updatePhase.set("available");
  } catch (error) {
    updateError.set(String(error));
    updatePhase.set("error");
  }
}

async function installUpdate() {
  updatePhase.set("downloading");
  updateProgress.set(0);
  try {
    await downloadUpdate((progress) => {
      updateProgress.set(
        progress.total
          ? Math.round((progress.received / progress.total) * 100)
          : 0,
      );
    });
    updatePhase.set("installing");
    await installAndRestart();
  } catch (error) {
    updateError.set(String(error));
    updatePhase.set("error");
  }
}

/** A row: a label, a caption and the control on the right. */
function Row(props: { label: string; caption?: string; children: JSX.Element }) {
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
        <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().text }}>{props.label}</Text>
        {props.caption ? (
          <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted, numberOfLines: 2 }}>
            {props.caption}
          </Text>
        ) : null}
      </View>
      <View style={{ width: 260, alignItems: "flex-end" }}>{props.children}</View>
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
      {props.options.map((option) => (
        <View
          role="radio"
          accessibilityState={{ checked: props.value === option.value }}
          onPress={() => props.onChange(option.value)}
          style={{
            height: 32,
            paddingLeft: 12,
            paddingRight: 12,
            alignItems: "center",
            justifyContent: "center",
            backgroundColor:
              props.value === option.value ? ui().accent : ui().page,
            ...motion(140),
          }}
          hoverStyle={{
            backgroundColor:
              props.value === option.value ? ui().accent : ui().hover,
          }}
        >
          <Text
            style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
              fontSize: fs(12),
              color: props.value === option.value ? ui().accentText : ui().text,
            }}
          >
            {option.label}
          </Text>
        </View>
      ))}
    </View>
  );
}

function Toggle(props: {
  value: boolean;
  disabled?: boolean;
  testID?: string;
  onChange: (value: boolean) => void;
}) {
  return (
    <View
      role="switch"
      testID={props.testID}
      accessibilityState={{ checked: props.value, disabled: props.disabled }}
      onPress={() => !props.disabled && props.onChange(!props.value)}
      style={{
        width: 44,
        height: 24,
        borderRadius: 12,
        padding: 2,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "flex-start",
        backgroundColor: props.value ? ui().accent : ui().border,
        opacity: props.disabled ? 0.5 : 1,
        ...motion(180),
      }}
    >
      <View
        style={{
          width: 20,
          height: 20,
          borderRadius: 10,
          backgroundColor: props.value ? ui().accentText : ui().page,
          translate: props.value ? [20, 0] : [0, 0],
          ...motion(180),
        }}
      />
    </View>
  );
}

function Button(props: {
  label: string;
  onPress: () => void;
  disabled?: boolean;
  primary?: boolean;
}) {
  return (
    <View
      role="button"
      accessibilityState={{ disabled: props.disabled }}
      onPress={props.disabled ? undefined : props.onPress}
      style={{
        height: 32,
        paddingLeft: 14,
        paddingRight: 14,
        borderRadius: 5,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: props.primary ? ui().accent : "transparent",
        borderWidth: props.primary ? 0 : 1,
        borderColor: ui().border,
        opacity: props.disabled ? 0.45 : 1,
        ...motion(140),
      }}
      hoverStyle={{
        backgroundColor: props.primary ? ui().accent : ui().hover,
        opacity: props.disabled ? 0.45 : 0.95,
      }}
    >
      <Text
        style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
          fontSize: fs(12),
          color: props.primary ? ui().accentText : ui().text,
        }}
      >
        {props.label}
      </Text>
    </View>
  );
}

/** Seven radio swatches: each draws its own accent for the current scheme. */
function ThemeColorPicker() {
  const dark = colorScheme() === "dark";
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
      {THEME_COLORS.map((option) => {
        const active = settings().themeColor === option.id;
        return (
          <View
            role="radio"
            testID={`theme-color-${option.id}`}
            accessibilityLabel={t(option.label as Key)}
            accessibilityState={{ checked: active }}
            tooltip={t(option.label as Key)}
            onPress={() => update({ themeColor: option.id })}
            style={{
              width: 28,
              height: 28,
              borderRadius: 14,
              alignItems: "center",
              justifyContent: "center",
              borderWidth: 2,
              borderColor: active ? ui().text : "transparent",
              ...motion(140),
            }}
            hoverStyle={{ opacity: 0.8 }}
          >
            <View
              style={{
                width: 18,
                height: 18,
                borderRadius: 9,
                backgroundColor: dark ? option.dark : option.light,
              }}
            />
          </View>
        );
      })}
    </View>
  );
}

const PAGES: { value: PageId; label: () => string }[] = [
  { value: "processes", label: () => t("Processes") },
  { value: "performance", label: () => t("Performance") },
  { value: "details", label: () => t("Details") },
  { value: "apphistory", label: () => t("App history") },
];

/** The language combobox: a styled trigger and a styled popup, since the app
 * carries no Tailwind theme tokens to fall back on. */
function LanguagePicker() {
  const chosen = () => settings().language ?? "system";
  return (
    <Select
      testID="language-select"
      value={chosen()}
      onChange={(event) =>
        update({
          language:
            !event.value || event.value === "system" ? null : event.value,
        })
      }
      items={[
        { value: "system", title: t("Follow system") },
        ...availableLanguages().map((language) => ({
          value: language.tag,
          title: language.name,
        })),
      ]}
      renderItem={(entry) => {
        const active = entry.value === chosen();
        return (
          <View
            testID={`language-${entry.value}`}
            style={{
              height: 32,
              flexDirection: "row",
              alignItems: "center",
              gap: 8,
              paddingLeft: 10,
              paddingRight: 10,
              borderRadius: 4,
              backgroundColor: active ? ui().subtle : "transparent",
              ...motion(120),
            }}
            hoverStyle={{ backgroundColor: ui().hover }}
          >
            <Text
              style={{ fontFamily: uiFont(), letterSpacing: tracking(),
                flex: 1,
                fontSize: fs(12),
                color: active ? ui().railActive : ui().text,
                fontWeight: active ? "600" : bodyWeight(),
                numberOfLines: 1,
              }}
            >
              {entry.title}
            </Text>
            {entry.value === "system" ? (
              <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted, numberOfLines: 1 }}>
                {languageName(locale())}
              </Text>
            ) : null}
          </View>
        );
      }}
      popupStyle={{
        backgroundColor: ui().page,
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 6,
        paddingTop: 4,
        paddingBottom: 4,
        boxShadow: [{ x: 0, y: 4, blur: 14, color: "#00000033" }],
      }}
      listStyle={{ gap: 1 }}
      trigger={
        <View
          style={{
            width: 220,
            height: 32,
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
            paddingLeft: 10,
            paddingRight: 8,
            borderRadius: 5,
            borderWidth: 1,
            borderColor: ui().border,
            backgroundColor: ui().page,
            ...motion(140),
          }}
          hoverStyle={{ backgroundColor: ui().hover }}
        >
          <Text
            style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), flex: 1, fontSize: fs(12), color: ui().text, numberOfLines: 1 }}
          >
            {settings().language
              ? languageName(settings().language!)
              : `${t("Follow system")} · ${languageName(locale())}`}
          </Text>
          <Icon glyph={GLYPH.chevronDown} size={10} color={ui().muted} />
        </View>
      }
    />
  );
}

/** The installed system fonts, searchable; the first row keeps the app's own. */
function FontPicker() {
  const chosen = () => settings().fontFamily || "system";
  return (
    <Select
      testID="font-select"
      value={chosen()}
      onChange={(event) =>
        update({
          fontFamily:
            !event.value || event.value === "system" ? "" : event.value,
        })
      }
      items={[
        { value: "system", title: t("Follow system") },
        ...SYSTEM_FONTS.map((family) => ({ value: family, title: family })),
      ]}
      renderItem={(entry) => {
        const active = entry.value === chosen();
        return (
          <View
            style={{
              height: 32,
              flexDirection: "row",
              alignItems: "center",
              gap: 8,
              paddingLeft: 10,
              paddingRight: 10,
              borderRadius: 4,
              backgroundColor: active ? ui().subtle : "transparent",
              ...motion(120),
            }}
            hoverStyle={{ backgroundColor: ui().hover }}
          >
            <Text
              style={{ letterSpacing: tracking(),
                flex: 1,
                fontSize: fs(12),
                fontFamily:
                  entry.value === "system" ? undefined : entry.title,
                color: active ? ui().railActive : ui().text,
                fontWeight: active ? "600" : bodyWeight(),
                numberOfLines: 1,
              }}
            >
              {entry.title}
            </Text>
          </View>
        );
      }}
      popupStyle={{
        backgroundColor: ui().page,
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 6,
        paddingTop: 4,
        paddingBottom: 4,
        boxShadow: [{ x: 0, y: 4, blur: 14, color: "#00000033" }],
      }}
      listStyle={{ gap: 1 }}
      trigger={
        <View
          style={{
            width: 220,
            height: 32,
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
            paddingLeft: 10,
            paddingRight: 8,
            borderRadius: 5,
            borderWidth: 1,
            borderColor: ui().border,
            backgroundColor: ui().page,
            ...motion(140),
          }}
          hoverStyle={{ backgroundColor: ui().hover }}
        >
          <Text
            style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
              flex: 1,
              fontSize: fs(12),
              color: ui().text,
              numberOfLines: 1,
            }}
          >
            {settings().fontFamily || t("Follow system")}
          </Text>
          <Icon glyph={GLYPH.chevronDown} size={10} color={ui().muted} />
        </View>
      }
    />
  );
}

/** The regular body weight; headings and emphasis keep their own weights. */
function FontWeightPicker() {
  const chosen = () => String(settings().fontWeight);
  const current = () =>
    FONT_WEIGHTS.find((option) => String(option.value) === chosen()) ??
    FONT_WEIGHTS[1];
  return (
    <Select
      testID="font-weight-select"
      value={chosen()}
      onChange={(event) => {
        const weight = Number(event.value);
        if (isFontWeight(weight)) update({ fontWeight: weight });
      }}
      items={FONT_WEIGHTS.map((option) => ({
        value: String(option.value),
        title: t(option.label as Key),
      }))}
      renderItem={(entry) => {
        const active = entry.value === chosen();
        return (
          <View
            testID={`font-weight-${entry.value}`}
            style={{
              height: 32,
              flexDirection: "row",
              alignItems: "center",
              gap: 8,
              paddingLeft: 10,
              paddingRight: 10,
              borderRadius: 4,
              backgroundColor: active ? ui().subtle : "transparent",
              ...motion(120),
            }}
            hoverStyle={{ backgroundColor: ui().hover }}
          >
            <Text
              style={{ fontFamily: uiFont(), letterSpacing: tracking(),
                flex: 1,
                fontSize: fs(12),
                color: active ? ui().railActive : ui().text,
                fontWeight: active ? "600" : bodyWeight(),
                numberOfLines: 1,
              }}
            >
              {entry.title}
            </Text>
          </View>
        );
      }}
      popupStyle={{
        backgroundColor: ui().page,
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 6,
        paddingTop: 4,
        paddingBottom: 4,
        boxShadow: [{ x: 0, y: 4, blur: 14, color: "#00000033" }],
      }}
      listStyle={{ gap: 1 }}
      trigger={
        <View
          style={{
            width: 220,
            height: 32,
            flexDirection: "row",
            alignItems: "center",
            gap: 8,
            paddingLeft: 10,
            paddingRight: 8,
            borderRadius: 5,
            borderWidth: 1,
            borderColor: ui().border,
            backgroundColor: ui().page,
            ...motion(140),
          }}
          hoverStyle={{ backgroundColor: ui().hover }}
        >
          <Text
            style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
              flex: 1,
              fontSize: fs(12),
              color: ui().text,
              numberOfLines: 1,
            }}
          >
            {t(current().label as Key)}
          </Text>
          <Icon glyph={GLYPH.chevronDown} size={10} color={ui().muted} />
        </View>
      }
    />
  );
}

function StepButton(props: {
  id: string;
  glyph: string;
  disabled: boolean;
  onPress: () => void;
}) {
  return (
    <View
      role="button"
      testID={props.id}
      accessibilityState={{ disabled: props.disabled }}
      onPress={props.disabled ? undefined : props.onPress}
      style={{
        width: 26,
        height: 26,
        borderRadius: 4,
        alignItems: "center",
        justifyContent: "center",
        opacity: props.disabled ? 0.35 : 1,
        ...motion(120),
      }}
      hoverStyle={{ backgroundColor: ui().hover }}
    >
      <Icon glyph={props.glyph} size={10} color={ui().text} />
    </View>
  );
}

/** Base body size, 9–28: every point size in the app scales with it. */
function FontSizeStepper() {
  const size = () => settings().fontSize;
  return (
    <View
      style={{
        width: 140,
        height: 32,
        flexDirection: "row",
        alignItems: "center",
        paddingLeft: 10,
        paddingRight: 3,
        gap: 2,
        borderRadius: 5,
        borderWidth: 1,
        borderColor: ui().border,
        backgroundColor: ui().page,
      }}
    >
      <Text
        testID="font-size-value"
        style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), flex: 1, fontSize: fs(12), color: ui().text }}
      >
        {String(size())}
      </Text>
      <StepButton
        id="font-size-down"
        glyph={GLYPH.chevronDown}
        disabled={size() <= FONT_MIN}
        onPress={() => update({ fontSize: clampFontSize(size() - 1) })}
      />
      <StepButton
        id="font-size-up"
        glyph={GLYPH.chevronUp}
        disabled={size() >= FONT_MAX}
        onPress={() => update({ fontSize: clampFontSize(size() + 1) })}
      />
    </View>
  );
}

export function SettingsPage() {
  const info = appInfo();
  const shell = shellInfo();
  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      <PageHeading title={t("Settings")} />
      <Scroll
        testID="settings-scroll"
        style={{ flex: 1 }}
        contentStyle={{
          paddingLeft: 20,
          paddingRight: 20,
          paddingBottom: 24,
          gap: 12,
        }}
      >
        <Card title={t("Appearance")}>
          <Row
            label={t("Theme")}
            caption={t("Follow Windows, or force one appearance")}
          >
            <Segmented<AppSettings["appearance"]>
              value={settings().appearance}
              onChange={(appearance) => update({ appearance })}
              options={[
                { value: "system", label: t("Follow system") },
                { value: "light", label: t("Light theme") },
                { value: "dark", label: t("Dark theme") },
              ]}
            />
          </Row>
          <Row
            label={t("Theme color")}
            caption={t("Apply a color to the whole interface")}
          >
            <ThemeColorPicker />
          </Row>
          <Row
            label={t("Animations")}
            caption={t("Animate the navigation flyout, page changes and notifications")}
          >
            <Toggle
              testID="animations-toggle"
              value={settings().animations}
              onChange={(animations) => update({ animations })}
            />
          </Row>
          <Row
            label={t("Language")}
            caption={t("Interface display language; follows the system by default")}
          >
            <LanguagePicker />
          </Row>
        </Card>
        <Card title={t("Font")}>
          <Row
            label={t("Interface font")}
            caption={t("Choose an installed system font; text without an explicit font uses it")}
          >
            <FontPicker />
          </Row>
          <Row
            label={t("Font size")}
            caption={t("Base text size (9-28); scales all text in the interface")}
          >
            <FontSizeStepper />
          </Row>
          <Row
            label={t("Font weight")}
            caption={t("Set the regular body weight; headings and emphasis keep their hierarchy")}
          >
            <FontWeightPicker />
          </Row>
          <Row
            label={t("Font width")}
            caption={t("Adjust the spacing between characters")}
          >
            <Segmented<FontWidth>
              value={settings().fontWidth}
              onChange={(fontWidth) => update({ fontWidth })}
              options={FONT_WIDTHS.map((option) => ({
                value: option.id,
                label: t(option.label as Key),
              }))}
            />
          </Row>
        </Card>
        <Card title={t("Behavior")}>
          <Row label={t("Start page")} caption={t("The page the window opens on")}>
            <Segmented<PageId>
              value={settings().startPage}
              onChange={(startPage) => update({ startPage })}
              options={PAGES.map((page) => ({
                value: page.value,
                label: page.label(),
              }))}
            />
          </Row>
          <Row
            label={t("Refresh rate")}
            caption={t("How often the sampler takes a new sample")}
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
            label={t("Replace Task Manager")}
            caption={t("Point taskmgr.exe at this app (needs an elevated run)")}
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
        <Card title={t("Administrator")}>
          <Row
            label={
              elevated()
                ? t("Running elevated")
                : t("Standard rights — some readings are limited")
            }
            caption={
              elevated()
                ? t("This app runs with administrator rights, so its readings include every process")
                : t("Per-process network usage needs administrator rights")
            }
          >
            <Button
              label={t("Restart elevated")}
              disabled={elevated()}
              onPress={() => act(Actions.restartElevated(), tr("Restart elevated"))}
            />
          </Row>
          <Row
            label={t("Always start elevated")}
            caption={t("Startup impact needs administrator rights")}
          >
            <Toggle
              value={startsElevated()}
              onChange={(on) => {
                if (act(Actions.setStartsElevated(on))) {
                  setTimeout(refreshElevation, 1500);
                }
              }}
            />
          </Row>
        </Card>
        <Card title={t("About RTaskManager")}>
          <Row
            label={tr("Version %{0}", info.version ?? shell.version ?? "—")}
            caption={info.development ? t("development build") : t("release build")}
          >
            <Button
              label={
                updatePhase() === "checking"
                  ? t("Checking for updates…")
                  : t("Check for updates")
              }
              disabled={
                updatePhase() === "checking" || updatePhase() === "downloading"
              }
              onPress={() => void checkUpdates()}
            />
          </Row>
          <Row
            label={t("Open the release page")}
            caption={t("Download page of the project")}
          >
            <Button
              label={t("Open the release page")}
              onPress={() =>
                act(
                  Actions.openUrl(
                    "https://github.com/sekzerd/RTaskManager/releases/latest",
                  ),
                )
              }
            />
          </Row>
          {updatePhase() === "current" ? (
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted }}>
              {tr("You are up to date (version %{0})", info.version ?? "")}
            </Text>
          ) : null}
          {updatePhase() === "available" ? (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 12 }}>
              <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().text }}>
                {tr(
                  "A new version is available: %{0} (current %{1})",
                  updateVersion(),
                  info.version ?? "",
                )}
              </Text>
              <Button
                label={t("Update now")}
                primary
                disabled={!updateInstallable()}
                onPress={() => void installUpdate()}
              />
            </View>
          ) : null}
          {updatePhase() === "downloading" ? (
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted }}>
              {`${t("Downloading update…")} ${updateProgress()}%`}
            </Text>
          ) : null}
          {updatePhase() === "installing" ? (
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted }}>
              {t("Update installed, restarting…")}
            </Text>
          ) : null}
          {updatePhase() === "error" ? (
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().danger, numberOfLines: 3 }}>
              {tr("Update check failed: %{0}", updateError())}
            </Text>
          ) : null}
        </Card>
      </Scroll>
    </View>
  );
}
