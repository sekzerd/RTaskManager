// RTaskManager — the nsh shell: a Windows 11 title bar of our own, the icon
// rail, the page switch and the overlays. Data comes from the Rust sampler
// through `lib/state`; nothing here touches the system directly.

import { createMotion, effect, mount, setColorScheme, signal, Text, View, Scroll } from "nsh";
import { Window, titleBar } from "nsh/desktop";
import { Input } from "nsh/base";
import { Actions } from "rtaskmanager-native";
import { GLYPH, Icon, Toast } from "./components";
import {
  act,
  historyRange,
  searchQuery,
  setHistoryRange,
  toastKind,
  toastText,
} from "./lib/state";
import { detailsPid, openDetails, page, type PageId } from "./lib/nav";
import {
  animationsEnabled,
  bodyWeight,
  displayFont,
  fs,
  motion,
  tracking,
  ui,
  uiFont,
} from "./lib/theme";
import { AppHistoryPage } from "./pages/apphistory";
import { ConnectionsPage } from "./pages/connections";
import { DetailsPage } from "./pages/details";
import { PerformancePage } from "./pages/performance";
import { ProcessesPage } from "./pages/processes";
import { ServicesPage } from "./pages/services";
import { SettingsPage, settings } from "./pages/settings";
import { StartupPage } from "./pages/startup";
import { UsersPage } from "./pages/users";
import { t } from "./lib/i18n";

export type { PageId } from "./lib/nav";

/** The rail's items; a function so their labels follow the language. */
function navItems(): { id: PageId; label: string; glyph: string }[] {
  return [
  { id: "processes", label: t("Processes"), glyph: GLYPH.processes },
  { id: "performance", label: t("Performance"), glyph: GLYPH.performance },
  { id: "apphistory", label: t("App history"), glyph: GLYPH.appHistory },
  { id: "startup", label: t("Startup apps"), glyph: GLYPH.startup },
  { id: "users", label: t("Users"), glyph: GLYPH.users },
  { id: "services", label: t("Services"), glyph: GLYPH.services },
  { id: "connections", label: t("Connections"), glyph: GLYPH.connections },
    { id: "details", label: t("Details"), glyph: GLYPH.info },
  ];
}

const railExpanded = signal(false);
let booted = false;
const runTaskOpen = signal(false);
const runTaskText = signal("");

function applyAppearance() {
  const mode = settings().appearance;
  setColorScheme(mode === "dark" ? "dark" : mode === "light" ? "light" : "system");
}

function runTask() {
  const command = runTaskText().trim();
  if (!command) return;
  if (act(Actions.runTask(command), "Task started")) {
    runTaskText.set("");
    runTaskOpen.set(false);
  }
}

function RailItem(props: { id: PageId; label: string; glyph: string }) {
  return (
    <View
      role="tab"
      testID={`rail-${props.id}`}
      accessibilityLabel={props.label}
      accessibilityState={{ selected: page() === props.id }}
      tooltip={props.label}
      onPress={() => page.set(props.id)}
      style={{
        width: 44,
        height: 44,
        borderRadius: 6,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: page() === props.id ? ui().subtle : "transparent",
        borderLeftWidth: 0,
        ...motion(160),
      }}
      hoverStyle={{ backgroundColor: ui().hover }}
    >
      <Icon
        glyph={props.glyph}
        size={18}
        color={page() === props.id ? ui().railActive : ui().muted}
      />
    </View>
  );
}

function Rail() {
  return (
    <View
      style={{
        width: 56,
        paddingTop: 8,
        paddingBottom: 8,
        gap: 2,
        alignItems: "center",
        backgroundColor: ui().shell,
        borderRightWidth: 1,
        borderColor: ui().border,
        opacity: railExpanded() ? 0 : 1,
        ...motion(160),
      }}
    >
      <View
        role="button"
        testID="rail-toggle"
        accessibilityLabel={t("Show")}
        onPress={() => railExpanded.update((open) => !open)}
        style={{
          width: 44,
          height: 40,
          borderRadius: 6,
          alignItems: "center",
          justifyContent: "center",
          ...motion(140),
        }}
        hoverStyle={{ backgroundColor: ui().hover }}
      >
        <Icon glyph={GLYPH.menu} size={18} color={ui().text} />
      </View>
      {navItems().map((item) => (
        <RailItem id={item.id} label={item.label} glyph={item.glyph} />
      ))}
      <View style={{ flex: 1 }} />
      <RailItem id="settings" label={t("Settings")} glyph={GLYPH.settings} />
    </View>
  );
}

/**
 * The rail, opened: the same rows at the same heights and gaps, so every icon
 * keeps its y and only slides right, with the labels taking the room the panel
 * grows into. The motion is `fadeInLeft`, which is exactly that movement.
 */
function RailOverlay() {
  const slide = createMotion(
    animationsEnabled() ? { enter: "fadeInLeft", duration: 220 } : {},
  );
  return (
    <View
      testID="rail-overlay"
      style={{
        position: "absolute",
        left: 0,
        top: 52,
        bottom: 0,
        width: 300,
        paddingTop: 8,
        paddingBottom: 8,
        gap: 2,
        backgroundColor: ui().shell,
        borderRightWidth: 1,
        borderColor: ui().border,
        ...slide.style,
      }}
    >
      <View style={{ height: 40, flexDirection: "row", alignItems: "center" }}>
        <View
          role="button"
          testID="rail-close"
          accessibilityLabel={t("Close")}
          onPress={() => railExpanded.set(false)}
          style={{
            width: 44,
            height: 40,
            marginLeft: 6,
            borderRadius: 6,
            alignItems: "center",
            justifyContent: "center",
            ...motion(140),
          }}
          hoverStyle={{ backgroundColor: ui().hover }}
        >
          <Icon glyph={GLYPH.menu} size={18} color={ui().text} />
        </View>
        <Text
          style={{ fontFamily: uiFont(), letterSpacing: tracking(),
            marginLeft: 10,
            fontSize: fs(13),
            fontWeight: "600",
            color: ui().text,
          }}
        >
          RTaskManager
        </Text>
      </View>
      {navItems().map((item) => (
        <OverlayItem id={item.id} label={item.label} glyph={item.glyph} />
      ))}
      <View style={{ flex: 1 }} />
      <OverlayItem id="settings" label={t("Settings")} glyph={GLYPH.settings} />
    </View>
  );
}

/** One row of the opened rail: the rail's 44 px row, widened for its label. */
function OverlayItem(props: { id: PageId; label: string; glyph: string }) {
  return (
    <View
      role="button"
      testID={`overlay-${props.id}`}
      accessibilityState={{ selected: page() === props.id }}
      onPress={() => {
        page.set(props.id);
        railExpanded.set(false);
      }}
      style={{
        height: 44,
        marginLeft: 6,
        marginRight: 6,
        borderRadius: 6,
        flexDirection: "row",
        alignItems: "center",
        backgroundColor: page() === props.id ? ui().subtle : "transparent",
        ...motion(160),
      }}
      hoverStyle={{ backgroundColor: ui().hover }}
    >
      <View style={{ width: 44, alignItems: "center", justifyContent: "center" }}>
        <Icon
          glyph={props.glyph}
          size={18}
          color={page() === props.id ? ui().railActive : ui().muted}
        />
      </View>
      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().text }}>{props.label}</Text>
    </View>
  );
}

function TitleBar() {
  const bar = titleBar();
  return (
    <View
      desktop={{ windowDrag: true }}
      style={{
        height: 52,
        flexDirection: "row",
        alignItems: "center",
        paddingLeft: Math.max(12, bar.left + 12),
        // Windows draws the minimize/maximize/close buttons over the right
        // end of a hidden title bar; 46 px each at 100 %. `titleBar().right`
        // is the reported width, and the fallback keeps the buttons from
        // landing on top of our own.
        paddingRight: Math.max(bar.right, 138) + 10,
        gap: 10,
        backgroundColor: ui().shell,
        borderBottomWidth: 1,
        borderColor: ui().border,
        flexShrink: 0,
      }}
    >
      <View
        testID="app-mark"
        style={{
          width: 20,
          height: 20,
          borderRadius: 4,
          backgroundColor: ui().accent,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <Text
          style={{ letterSpacing: tracking(),
            fontSize: fs(10),
            fontWeight: "700",
            color: ui().accentText,
            fontFamily: displayFont(),
          }}
        >
          RT
        </Text>
      </View>
      <Text testID="app-title" style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().text, numberOfLines: 1 }}>
        RTaskManager
      </Text>
      <View style={{ flex: 1 }} />
      <View
        desktop={{ windowDrag: false }}
        style={{
          width: 320,
          height: 30,
          borderRadius: 5,
          borderWidth: 1,
          borderColor: ui().border,
          backgroundColor: ui().page,
          flexDirection: "row",
          alignItems: "center",
          paddingLeft: 8,
          gap: 6,
          ...motion(160),
        }}
        focusWithinStyle={{ borderColor: ui().accent }}
      >
        <Icon glyph={GLYPH.search} size={13} color={ui().muted} />
        <Input
          testID="search"
          value={searchQuery()}
          placeholder={t("Search processes")}
          onChange={({ value }) => searchQuery.set(value)}
          style={{
            flex: 1,
            fontFamily: uiFont(),
            fontSize: fs(12),
            fontWeight: bodyWeight(),
            letterSpacing: tracking(),
            color: ui().text,
            height: 28,
          }}
        />
      </View>
      <View style={{ flex: 1 }} />
      <View
        role="button"
        testID="titlebar-action"
        tooltip={t("Run new task")}
        onPress={() => runTaskOpen.set(true)}
        style={{ width: 32, height: 32, borderRadius: 5, alignItems: "center", justifyContent: "center", ...motion(140) }}
        hoverStyle={{ backgroundColor: ui().hover }}
      >
        <Icon glyph={GLYPH.plus} size={16} color={ui().muted} />
      </View>
    </View>
  );
}

function RunTaskDialog() {
  if (!runTaskOpen()) return null;
  const fade = createMotion(
    animationsEnabled() ? { enter: "fadeIn", duration: 140 } : {},
  );
  const pop = createMotion(
    animationsEnabled() ? { enter: "zoomIn", duration: 160 } : {},
  );
  return (
    <View
      style={{
        position: "absolute",
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
        alignItems: "center",
        justifyContent: "center",
        backgroundColor: ui().dark ? "#00000066" : "#00000033",
        ...fade.style,
      }}
    >
      <View
        style={{
          width: 460,
          backgroundColor: ui().page,
          borderRadius: 8,
          borderWidth: 1,
          borderColor: ui().border,
          padding: 20,
          gap: 14,
          ...pop.style,
        }}
      >
        <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(20), fontWeight: "600", color: ui().text }}>
          {t("Run new task")}
        </Text>
        <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().muted }}>
          {t("Create a new process with the current user's privileges — a program path, arguments or a URL")}
        </Text>
        <Input
          value={runTaskText()}
          placeholder={`${t("Open")}:`}
          onChange={({ value }) => runTaskText.set(value)}
          onSubmit={() => runTask()}
          style={{
            height: 32,
            borderRadius: 5,
            borderWidth: 1,
            borderColor: ui().border,
            paddingLeft: 8,
            fontFamily: uiFont(),
            fontSize: fs(13),
            fontWeight: bodyWeight(),
            letterSpacing: tracking(),
            color: ui().text,
            ...motion(140),
          }}
          focusStyle={{ borderColor: ui().accent }}
        />
        <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 8 }}>
          <View
            role="button"
            onPress={() => runTaskOpen.set(false)}
            style={{ height: 32, paddingLeft: 16, paddingRight: 16, borderRadius: 5, borderWidth: 1, borderColor: ui().border, alignItems: "center", justifyContent: "center", ...motion(140) }}
            hoverStyle={{ backgroundColor: ui().hover }}
          >
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().text }}>{t("Cancel")}</Text>
          </View>
          <View
            role="button"
            onPress={() => runTask()}
            style={{ height: 32, paddingLeft: 16, paddingRight: 16, borderRadius: 5, backgroundColor: ui().accent, alignItems: "center", justifyContent: "center", ...motion(140) }}
            hoverStyle={{ opacity: 0.9 }}
          >
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().accentText }}>OK</Text>
          </View>
        </View>
      </View>
    </View>
  );
}

const pageFade = createMotion();
let lastPage: PageId | "" = "";

export function App() {
  applyAppearance();
  if (!booted) {
    booted = true;
    page.set(settings().startPage);
  }
  effect(() => {
    const current = page();
    if (lastPage && current !== lastPage && animationsEnabled()) {
      pageFade.play("fadeIn", { duration: 160 });
    }
    lastPage = current;
  });
  return (
    <View style={{ flex: 1, backgroundColor: ui().page, flexDirection: "column" }}>
      <TitleBar />
      <View style={{ flex: 1, flexDirection: "row", minWidth: 0 }}>
        <Rail />
        <View style={{ flex: 1, minWidth: 0, backgroundColor: ui().page, ...pageFade.style }}>
          {page() === "performance" ? (
            <PerformancePage />
          ) : page() === "details" ? (
            <DetailsPage pid={detailsPid()} />
          ) : page() === "settings" ? (
            <SettingsPage />
          ) : page() === "services" ? (
            <ServicesPage />
          ) : page() === "users" ? (
            <UsersPage />
          ) : page() === "connections" ? (
            <ConnectionsPage />
          ) : page() === "startup" ? (
            <StartupPage />
          ) : page() === "apphistory" ? (
            <AppHistoryPage
              range={historyRange()}
              onRange={(range) => setHistoryRange(range)}
            />
          ) : (
            <ProcessesPage
              goDetails={openDetails}
              runTask={() => runTaskOpen.set(true)}
            />
          )}
        </View>
      </View>
      {railExpanded() ? (
        <>
          <View
            testID="rail-backdrop"
            onPress={() => railExpanded.set(false)}
            style={{
              position: "absolute",
              left: 300,
              top: 52,
              right: 0,
              bottom: 0,
            }}
          />
          <RailOverlay />
        </>
      ) : null}
      {runTaskOpen() ? <RunTaskDialog /> : null}
      {toastText() ? <Toast text={toastText()} error={toastKind() === "error"} /> : null}
    </View>
  );
}

mount(() => (
  <Window
    id="main"
    title={t("RTaskManager")}
    defaultSize={{ width: 920, height: 700 }}
    minSize={{ width: 780, height: 520 }}
    defaultPosition="center"
    titleBar={{ style: "hidden", height: 52 }}
  >
    <App />
  </Window>
));
