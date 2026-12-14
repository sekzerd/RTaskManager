// The pieces every page is built from: the shared page heading, the table
// header band, rows and cells, cards, toolbar buttons and the icon font.

import { Menu } from "nsh/desktop";
import { Image, Scroll, signal, Text, View } from "nsh";
import type { MenuItem } from "nsh/desktop";
import type { Bounds, JSX } from "nsh";
import { bodyWeight, FONT_ICON, fs, tracking, ui, uiFont } from "./lib/theme";
import { tileColor } from "./lib/format";
import { exeIcon } from "./lib/state";
import type { ContextMenuEvent } from "nsh";

/** A Windows 11 Fluent icon, drawn from the system's own icon font. */
export function Icon(props: { glyph: string; size?: number; color?: string }) {
  return (
    <Text
      style={{
        fontFamily: FONT_ICON,
        fontSize: props.size ?? 16,
        lineHeight: (props.size ?? 16) * 1.15,
        fontWeight: "normal",
        letterSpacing: 0,
        color: props.color ?? ui().muted,
      }}
    >
      {props.glyph}
    </Text>
  );
}

export const GLYPH = {
  processes: "\uE71D",
  performance: "\uE9D9",
  appHistory: "\uE917",
  startup: "\uE74A",
  users: "\uE716",
  services: "\uE90F",
  connections: "\uE909",
  settings: "\uE713",
  search: "\uE721",
  plus: "\uE710",
  menu: "\uE700",
  refresh: "\uE72C",
  play: "\uE768",
  stop: "\uE71A",
  warning: "\uE998",
  info: "\uE946",
  close: "\uE8BB",
  chevronDown: "\uE70D",
  chevronUp: "\uE70E",
  chevronRight: "\uE76C",
  leaf: "\uE9CA",
  disk: "\uE958",
  cpu: "\uE950",
  memory: "\uE964",
  display: "\uE7F4",
  up: "\uE74A",
  down: "\uE74B",
};

/** The 56 px band every page starts with, so titles never shift. */
export function PageHeading(props: {
  title: string;
  subtitle?: string;
  children?: JSX.Element;
}) {
  return (
    <View
      style={{
        height: 56,
        flexDirection: "row",
        alignItems: "center",
        paddingLeft: 20,
        paddingRight: 20,
        gap: 12,
        flexShrink: 0,
      }}
    >
      <View style={{ flex: 1, gap: 1 }}>
        <Text
          style={{ fontFamily: uiFont(), letterSpacing: tracking(),
            fontSize: fs(22),
            fontWeight: "600",
            color: ui().text,
            numberOfLines: 1,
          }}
        >
          {props.title}
        </Text>
        {props.subtitle ? (
          <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted, numberOfLines: 1 }}>
            {props.subtitle}
          </Text>
        ) : null}
      </View>
      {props.children}
    </View>
  );
}

export function ToolButton(props: {
  label?: string;
  glyph?: string;
  onPress?: () => void;
  disabled?: boolean;
  primary?: boolean;
}) {
  return (
    <View
      role="button"
      onPress={props.disabled ? undefined : props.onPress}
      style={{
        height: 32,
        paddingLeft: props.label ? 12 : 8,
        paddingRight: props.label ? 12 : 8,
        borderRadius: 5,
        flexDirection: "row",
        alignItems: "center",
        gap: 7,
        backgroundColor: props.primary ? ui().accent : "transparent",
        borderWidth: props.primary ? 0 : 1,
        borderColor: ui().border,
        opacity: props.disabled ? 0.45 : 1,
      }}
      hoverStyle={{ backgroundColor: props.primary ? ui().accent : ui().hover }}
      activeStyle={{ opacity: 0.7 }}
    >
      {props.glyph ? (
        <Icon
          glyph={props.glyph}
          size={14}
          color={props.primary ? ui().accentText : ui().text}
        />
      ) : null}
      {props.label ? (
        <Text
          style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
            fontSize: fs(13),
            color: props.primary ? ui().accentText : ui().text,
          }}
        >
          {props.label}
        </Text>
      ) : null}
    </View>
  );
}

export interface Column {
  key: string;
  label: string;
  /** Points; `0` makes the column flexible between `minWidth` and `maxWidth`. */
  width: number;
  /** The least width a flexible column keeps before the table scrolls. */
  minWidth?: number;
  /** The widest a flexible column grows; longer text is ellipsized. */
  maxWidth?: number;
  align?: "left" | "right";
}

export const ROW_PADDING = 12;

/**
 * Resolves flexible columns (`width: 0`) against the space `available` has for
 * columns: they start at `minWidth`, grow in proportion to their `maxWidth`
 * caps, and anything past every cap goes to the first flexible column. When
 * even the minimums do not fit, the columns keep their minimums and the table
 * becomes wider than the viewport, so the caller scrolls it sideways.
 */
export function resolveColumns(columns: Column[], available: number): Column[] {
  const minOf = (column: Column) => column.minWidth ?? 140;
  const maxOf = (column: Column) => Math.max(minOf(column), column.maxWidth ?? 420);
  const flex = columns.filter((column) => column.width <= 0);
  const fixedTotal = columns.reduce(
    (sum, column) => sum + (column.width > 0 ? column.width : 0),
    0,
  );
  const minTotal = fixedTotal + flex.reduce((sum, column) => sum + minOf(column), 0);
  const target = Math.max(available, minTotal);
  const widths = new Map<Column, number>();
  for (const column of columns) {
    if (column.width > 0) widths.set(column, column.width);
  }
  if (flex.length > 0) {
    let remaining = target - minTotal;
    const capacities = flex.map((column) => maxOf(column) - minOf(column));
    const capacityTotal = capacities.reduce((sum, value) => sum + value, 0);
    if (remaining > 0 && capacityTotal > 0) {
      const share = Math.min(remaining, capacityTotal);
      flex.forEach((column, index) => {
        widths.set(column, minOf(column) + (share * capacities[index]) / capacityTotal);
      });
      remaining -= share;
    } else {
      flex.forEach((column) => widths.set(column, minOf(column)));
    }
    if (remaining > 0) {
      const first = flex[0];
      widths.set(first, (widths.get(first) ?? minOf(first)) + remaining);
    }
  }
  return columns.map((column) => ({
    ...column,
    width: Math.round(widths.get(column) ?? (column.width > 0 ? column.width : minOf(column))),
  }));
}

/** The resolved pixel width of one column. */
export function columnWidth(columns: Column[], key: string): number {
  return columns.find((column) => column.key === key)?.width ?? 0;
}

/** The whole row box: the columns plus their side padding. */
export function tableRowWidth(columns: Column[]): number {
  return columns.reduce((sum, column) => sum + column.width, 0) + ROW_PADDING * 2;
}

/** One header band for every table in the app. */
export function TableHead(props: {
  columns: Column[];
  sort?: string;
  descending?: boolean;
  onSort?: (key: string) => void;
}) {
  const fixed = props.columns.length > 0 && props.columns.every((column) => column.width > 0);
  return (
    <View
      style={{
        height: 34,
        flexDirection: "row",
        alignItems: "center",
        backgroundColor: ui().subtle,
        borderBottomWidth: 1,
        borderColor: ui().border,
        paddingLeft: ROW_PADDING,
        paddingRight: ROW_PADDING,
        flexShrink: 0,
        width: fixed ? tableRowWidth(props.columns) : undefined,
      }}
    >
      {props.columns.map((column) => (
        <View
          onPress={() => props.onSort?.(column.key)}
          style={{
            width: column.width > 0 ? column.width : undefined,
            flexGrow: column.width > 0 ? 0 : 1,
            flexShrink: column.width > 0 ? 0 : 1,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: column.align === "right" ? "flex-end" : "flex-start",
            gap: 4,
            paddingLeft: 4,
            paddingRight: 4,
          }}
          hoverStyle={{ opacity: 0.75 }}
        >
          <Text
            style={{
              fontFamily: uiFont(),
              letterSpacing: tracking(),
              fontSize: fs(12),
              color: props.sort === column.key ? ui().text : ui().muted,
              fontWeight: props.sort === column.key ? "600" : bodyWeight(),
              numberOfLines: 1,
              textOverflow: "ellipsis",
              flexShrink: 1,
              minWidth: 0,
            }}
          >
            {column.label}
          </Text>
          {props.sort === column.key ? (
            <Icon
              glyph={props.descending ? GLYPH.down : GLYPH.up}
              size={9}
              color={ui().muted}
            />
          ) : null}
        </View>
      ))}
    </View>
  );
}

/** The rounded, bordered surface a table or list sits in. */
export function TableFrame(props: {
  children: JSX.Element;
  style?: object;
  onLayout?: (event: { bounds: Bounds }) => void;
}) {
  return (
    <View
      onLayout={props.onLayout}
      style={{
        flex: 1,
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 8,
        overflow: "hidden",
        backgroundColor: ui().page,
        ...props.style,
      }}
    >
      {props.children}
    </View>
  );
}

export function Cell(props: {
  width: number;
  text: string;
  align?: "left" | "right";
  muted?: boolean;
  strong?: boolean;
  background?: string;
  /** Some rows take the press on every column, not just the name. */
  onPress?: () => void;
}) {
  return (
    <View
      onPress={props.onPress}
      style={{
        width: props.width > 0 ? props.width : undefined,
        flexGrow: props.width > 0 ? 0 : 1,
        flexShrink: props.width > 0 ? 0 : 1,
        height: "100%",
        paddingLeft: 4,
        paddingRight: 4,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: props.align === "right" ? "flex-end" : "flex-start",
        backgroundColor: props.background ?? "transparent",
      }}
    >
      <Text
        style={{ fontFamily: uiFont(), letterSpacing: tracking(),
          fontSize: fs(13),
          color: props.muted ? ui().muted : ui().text,
          fontWeight: props.strong ? "600" : bodyWeight(),
          // One line, cut with "…" when the column is narrower than the text:
          // a long name never wraps and never pushes its row out of line.
          numberOfLines: 1,
          textOverflow: "ellipsis",
          flexShrink: 1,
          minWidth: 0,
        }}
      >
        {props.text}
      </Text>
    </View>
  );
}

/** A letter tile, for rows whose executable has no icon. */
export function LetterTile(props: { name: string; size?: number }) {
  const size = props.size ?? 20;
  const letter = (props.name.replace(/\.exe$/i, "")[0] ?? "?").toUpperCase();
  return (
    <View
      style={{
        width: size,
        height: size,
        borderRadius: size * 0.22,
        backgroundColor: tileColor(props.name),
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <Text
        style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: size * 0.55, color: "#FFFFFF", fontWeight: "600" }}
      >
        {letter}
      </Text>
    </View>
  );
}

/** The 20 px process icon, with the letter tile as its fallback. */
export function ProcIcon(props: { exe: string; name: string }) {
  const url = exeIcon(props.exe);
  return (
    <View style={{ width: 20, height: 20 }}>
      {url ? (
        <Image
          src={url}
          style={{ width: 20, height: 20 }}
        />
      ) : (
        <LetterTile name={props.name} />
      )}
    </View>
  );
}

/** The rounded card the detail panes use. */
export function Card(props: {
  title?: string;
  children: JSX.Element;
  style?: object;
}) {
  return (
    <View
      style={{
        backgroundColor: ui().card,
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 8,
        padding: 14,
        gap: 10,
        ...props.style,
      }}
    >
      {props.title ? (
        <Text style={{ fontFamily: uiFont(), letterSpacing: tracking(), fontSize: fs(13), fontWeight: "600", color: ui().text }}>
          {props.title}
        </Text>
      ) : null}
      {props.children}
    </View>
  );
}

/** A label-over-value pair, as the detail cards lay them out. */
export function Field(props: { label: string; value: string }) {
  // Values truncate instead of wrapping, so a long command line cannot change
  // a card's height.
  return (
    <View style={{ gap: 2, minWidth: 180, flexGrow: 1 }}>
      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().muted, numberOfLines: 1 }}>
        {props.label}
      </Text>
      <Text
        style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(),
          fontSize: fs(13),
          color: ui().text,
          numberOfLines: 1,
          textOverflow: "ellipsis",
          flexShrink: 1,
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

/**
 * The one-line bar every page puts under its table: the selected row's facts,
 * scrolling sideways instead of growing taller. A page keeps its table height
 * whatever a process reports.
 */
export function DetailsBar(props: {
  icon?: JSX.Element;
  title: string;
  fields: { label: string; value: string }[];
  action?: JSX.Element;
}) {
  return (
    <View
      testID="details-bar"
      style={{
        height: 56,
        flexShrink: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: 12,
        borderWidth: 1,
        borderColor: ui().border,
        borderRadius: 8,
        backgroundColor: ui().card,
        paddingLeft: 12,
        paddingRight: 10,
      }}
    >
      {props.icon}
      <Text
        style={{ fontFamily: uiFont(), letterSpacing: tracking(),
          fontSize: fs(13),
          fontWeight: "600",
          color: ui().text,
          numberOfLines: 1,
          flexShrink: 0,
        }}
      >
        {props.title}
      </Text>
      <Scroll
        horizontal
        style={{ flex: 1 }}
        contentStyle={{ flexDirection: "row", alignItems: "center", gap: 18 }}
      >
        {props.fields.map((field) => (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 5 }}>
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(11), color: ui().muted, numberOfLines: 1 }}>
              {field.label}
            </Text>
            <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(12), color: ui().text, numberOfLines: 1 }}>
              {field.value}
            </Text>
          </View>
        ))}
      </Scroll>
      {props.action}
    </View>
  );
}

/** Opens the platform's own context menu at the pointer. */
export function popupMenu(event: ContextMenuEvent, items: MenuItem[]) {
  void Menu.popup(items, event.pagePosition);
}

/** A vertical scroll area for pages that are not a single virtualized list. */
export function PageScroll(props: { children: JSX.Element }) {
  return (
    <Scroll
      style={{ flex: 1 }}
      contentStyle={{ paddingLeft: 20, paddingRight: 20, paddingBottom: 20, gap: 12 }}
    >
      {props.children}
    </Scroll>
  );
}

/** The empty state a page shows before its data arrives. */
export function Empty(props: { text: string }) {
  return (
    <View
      style={{ flex: 1, alignItems: "center", justifyContent: "center", gap: 8 }}
    >
      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: ui().muted }}>{props.text}</Text>
    </View>
  );
}

/** A thin usage bar: `ratio` is 0..1, the fill turns red past 90 %. */
export function Bar(props: { ratio: number }) {
  const ratio = Math.max(0, Math.min(1, props.ratio || 0));
  return (
    <View
      style={{
        height: 6,
        width: "100%",
        borderRadius: 3,
        backgroundColor: ui().border,
        overflow: "hidden",
      }}
    >
      <View
        style={{
          height: 6,
          width: `${Math.max(2, ratio * 100)}%`,
          borderRadius: 3,
          backgroundColor: ratio > 0.9 ? ui().danger : ui().accent,
        }}
      />
    </View>
  );
}

/** A toast pinned to the bottom of the window. */
export function Toast(props: { text: string; error: boolean }) {
  return (
    <View
      style={{
        position: "absolute",
        bottom: 20,
        alignSelf: "center",
        paddingLeft: 16,
        paddingRight: 16,
        paddingTop: 10,
        paddingBottom: 10,
        borderRadius: 8,
        backgroundColor: ui().dark ? "#3A3A3A" : "#2B2B2B",
        borderWidth: 1,
        borderColor: props.error ? ui().danger : ui().border,
      }}
    >
      <Text style={{ fontFamily: uiFont(), fontWeight: bodyWeight(), letterSpacing: tracking(), fontSize: fs(13), color: "#FFFFFF" }}>{props.text}</Text>
    </View>
  );
}

/** A row's own state, so hover and selection are one code path. */
export function useRowHover(initial: () => boolean) {
  const hover = signal(initial());
  return hover;
}
