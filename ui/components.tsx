// The pieces every page is built from: the shared page heading, the table
// header band, rows and cells, cards, toolbar buttons and the icon font.

import { Menu } from "nsh/desktop";
import { createMotion, Image, Overlay, Scroll, Storage, signal, Text, View } from "nsh";
import type { MenuItem } from "nsh/desktop";
import type { Bounds, JSX, ViewRef } from "nsh";
import {
  animationsEnabled,
  bodyWeight,
  COLOR_MOTION,
  FONT_ICON,
  fs,
  motion,
  tracking,
  ui,
  uiFont,
} from "./lib/theme";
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
        ...motion(160, COLOR_MOTION),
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
        ...motion(140),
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

/** Narrowest and widest a column may be dragged to. */
export const COLUMN_MIN_WIDTH = 48;
export const COLUMN_MAX_WIDTH = 800;

/** What the header reports back to its table's column layout. */
export interface ColumnController {
  move(key: string, toIndex: number): void;
  resize(key: string, width: number, commit?: boolean): void;
}

export interface ColumnLayout extends ColumnController {
  layout(available: number): Column[];
}

/**
 * One table's column preferences: the user's column order and the widths
 * they dragged, kept in nsh Storage under `columns:<id>`. `layout` resolves
 * the stored order and widths against the space the table has.
 */
export function createColumnLayout(
  id: string,
  columns: () => Column[],
): ColumnLayout {
  const order = signal<string[]>([]);
  const widths = signal<Record<string, number>>({});
  const storageKey = `columns:${id}`;

  void Storage.getItem(storageKey)
    .then((raw) => {
      if (!raw) return;
      const data = JSON.parse(raw) as { order?: unknown; widths?: unknown };
      if (Array.isArray(data.order)) {
        order.set(
          data.order.filter((key): key is string => typeof key === "string"),
        );
      }
      if (data.widths && typeof data.widths === "object") {
        const clean: Record<string, number> = {};
        for (const [key, value] of Object.entries(
          data.widths as Record<string, unknown>,
        )) {
          if (typeof value === "number" && Number.isFinite(value)) {
            clean[key] = Math.min(
              COLUMN_MAX_WIDTH,
              Math.max(COLUMN_MIN_WIDTH, Math.round(value)),
            );
          }
        }
        widths.set(clean);
      }
    })
    .catch(() => undefined);

  const save = () => {
    void Storage.setItem(
      storageKey,
      JSON.stringify({ order: order(), widths: widths() }),
    ).catch(() => undefined);
  };

  const ordered = (): Column[] => {
    const base = columns();
    const keys = order();
    if (keys.length === 0) return base;
    const byKey = new Map(base.map((column) => [column.key, column]));
    const out: Column[] = [];
    for (const key of keys) {
      const column = byKey.get(key);
      if (column) {
        out.push(column);
        byKey.delete(key);
      }
    }
    // Columns added to the definition later follow the saved ones.
    for (const column of base) {
      if (byKey.has(column.key)) out.push(column);
    }
    return out;
  };

  return {
    layout(available: number): Column[] {
      const overrides = widths();
      const cols = ordered().map((column) => {
        const width = overrides[column.key];
        return width === undefined
          ? column
          : { ...column, width, minWidth: undefined, maxWidth: undefined };
      });
      return resolveColumns(cols, available);
    },
    move(key: string, toIndex: number) {
      const keys = ordered().map((column) => column.key);
      const from = keys.indexOf(key);
      const target = Math.max(0, Math.min(keys.length - 1, toIndex));
      if (from === -1 || from === target) return;
      keys.splice(from, 1);
      keys.splice(target, 0, key);
      order.set(keys);
      save();
    },
    resize(key: string, width: number, commit = false) {
      if (!Number.isFinite(width)) return;
      const next = Math.min(
        COLUMN_MAX_WIDTH,
        Math.max(COLUMN_MIN_WIDTH, Math.round(width)),
      );
      widths.set({ ...widths(), [key]: next });
      if (commit) save();
    },
  };
}

/** One header band for every table in the app. Drag a title to move its
 * column; drag the column's edge to resize it. */
export function TableHead(props: {
  columns: Column[];
  sort?: string;
  descending?: boolean;
  onSort?: (key: string) => void;
  controller?: ColumnController;
}) {
  const fixed = props.columns.length > 0 && props.columns.every((column) => column.width > 0);
  const dragKey = signal("");
  const dragDx = signal(0);
  const dragDy = signal(0);
  const dragOriginX = signal(-1);
  const dragOriginY = signal(-1);
  const pressX = signal(0);
  const pressY = signal(0);
  const cellRefs = new Map<string, ViewRef>();
  const hoverStates = new Map<
    string,
    { read: () => boolean; set: (value: boolean) => void }
  >();
  const hoverState = (key: string) => {
    let entry = hoverStates.get(key);
    if (!entry) {
      const flag = signal(false);
      entry = { read: () => flag(), set: (value: boolean) => flag.set(value) };
      hoverStates.set(key, entry);
    }
    return entry;
  };
  const suppressSort = signal(false);
  const resizingKey = signal("");
  const resizeX = signal(0);
  const resizeStart = signal(0);
  const resizeDx = signal(0);

  const dropIndex = (key: string, dx: number): number => {
    const list = props.columns;
    const from = list.findIndex((column) => column.key === key);
    if (from < 0) return -1;
    let start = 0;
    for (let index = 0; index < from; index += 1) start += list[index].width;
    const center = start + list[from].width / 2 + dx;
    let acc = 0;
    for (let index = 0; index < list.length; index += 1) {
      if (center < acc + list[index].width) return index;
      acc += list[index].width;
    }
    return list.length - 1;
  };
  const dropBoundary = (): number => {
    const list = props.columns;
    const from = list.findIndex((column) => column.key === dragKey());
    if (from < 0) return -1;
    const target = dropIndex(dragKey(), dragDx());
    if (target < 0 || target === from) return -1;
    return target <= from ? target : target + 1;
  };
  const boundaryX = (): number => {
    const boundary = dropBoundary();
    if (boundary < 0) return 0;
    let x = ROW_PADDING;
    for (let index = 0; index < boundary; index += 1) {
      x += props.columns[index].width;
    }
    return x;
  };
  const finishDrag = (key: string) => {
    const from = props.columns.findIndex((column) => column.key === key);
    const target = dropIndex(key, dragDx());
    if (target >= 0 && target !== from) props.controller?.move(key, target);
    dragKey.set("");
    dragDx.set(0);
    dragDy.set(0);
    dragOriginX.set(-1);
    dragOriginY.set(-1);
  };
  const dragFromX = (): number => {
    const index = props.columns.findIndex((column) => column.key === dragKey());
    if (index < 0) return -1;
    let x = ROW_PADDING;
    for (let i = 0; i < index; i += 1) x += props.columns[i].width;
    return x;
  };
  const dragWidth = (): number =>
    props.columns.find((column) => column.key === dragKey())?.width ?? 0;
  const dragColumn = () =>
    props.columns.find((column) => column.key === dragKey());
  const resizePreviewX = (): number => {
    const index = props.columns.findIndex(
      (column) => column.key === resizingKey(),
    );
    if (index < 0) return -1;
    const width = Math.min(
      COLUMN_MAX_WIDTH,
      Math.max(COLUMN_MIN_WIDTH, resizeStart() + resizeDx()),
    );
    let x = ROW_PADDING;
    for (let i = 0; i < index; i += 1) x += props.columns[i].width;
    return x + width;
  };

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
        position: "relative",
        width: fixed ? tableRowWidth(props.columns) : undefined,
      }}
    >
      {dragKey() && dragFromX() >= 0 ? (
        <View
          style={{
            pointerEvents: "none",
            position: "absolute",
            top: 0,
            bottom: 0,
            left: dragFromX(),
            width: dragWidth(),
            backgroundColor: ui().accent,
            opacity: 0.18,
          }}
        />
      ) : null}
      {props.columns.map((column, columnIndex) => {
        const hover = hoverState(column.key);
        return (
          <View
            testID={`colhead-${column.key}`}
            onMouseEnter={() => hover.set(true)}
            onMouseLeave={() => hover.set(false)}
            ref={(node) => {
              if (node) cellRefs.set(column.key, node);
              else cellRefs.delete(column.key);
            }}
            onPress={() => {
              if (!suppressSort()) props.onSort?.(column.key);
            }}
            onTouchStart={(event) => {
              pressX.set(event.pageX);
              pressY.set(event.pageY);
              suppressSort.set(false);
              const node = cellRefs.get(column.key);
              if (node) {
                void node
                  .measure()
                  .then((measured) => {
                    if (!measured) return;
                    dragOriginX.set(measured.pagePosition.x);
                    dragOriginY.set(measured.pagePosition.y);
                  })
                  .catch(() => undefined);
              }
            }}
            onMoveShouldSetResponder={(_event, gesture) =>
              !!props.controller &&
              Math.abs(gesture.dx) > 5 &&
              Math.abs(gesture.dx) > Math.abs(gesture.dy)
            }
            onResponderGrant={() => {
              if (!props.controller) return false;
              suppressSort.set(true);
              dragKey.set(column.key);
              dragDx.set(0);
              return true;
            }}
            onResponderMove={(event) => {
              dragDx.set(event.pageX - pressX());
              dragDy.set(event.pageY - pressY());
            }}
            onResponderRelease={() => finishDrag(column.key)}
            onResponderTerminate={() => {
              dragKey.set("");
              dragDx.set(0);
              dragDy.set(0);
              dragOriginX.set(-1);
              dragOriginY.set(-1);
            }}
            onResponderTerminationRequest={() => false}
            style={{
              cursor: props.controller ? "grab" : "default",
              width: column.width > 0 ? column.width : undefined,
              flexGrow: column.width > 0 ? 0 : 1,
              flexShrink: column.width > 0 ? 0 : 1,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: column.align === "right" ? "flex-end" : "flex-start",
              height: "100%",
              gap: 4,
              paddingLeft: 4,
              paddingRight: 8,
              position: "relative",
              ...motion(140, COLOR_MOTION),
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
            {props.controller ? (
              <View
                testID={`colresize-${column.key}`}
                onTouchStart={(event) => {
                  resizeX.set(event.pageX);
                  resizeStart.set(column.width);
                  resizeDx.set(0);
                }}
                onMoveShouldSetResponder={(_event, gesture) =>
                  !!props.controller && Math.abs(gesture.dx) > 1
                }
                onResponderGrant={() => {
                  if (!props.controller) return false;
                  resizingKey.set(column.key);
                  return true;
                }}
                onResponderMove={(event) => {
                  resizeDx.set(event.pageX - resizeX());
                }}
                onResponderRelease={(event) => {
                  props.controller?.resize(
                    column.key,
                    resizeStart() + (event.pageX - resizeX()),
                    true,
                  );
                  resizingKey.set("");
                  resizeDx.set(0);
                }}
                onResponderTerminate={() => {
                  resizingKey.set("");
                  resizeDx.set(0);
                }}
                onResponderTerminationRequest={() => false}
                style={{
                  cursor: "col-resize",
                  position: "absolute",
                  top: 0,
                  bottom: 0,
                  right: 0,
                  width: 8,
                  zIndex: 3,
                  backgroundColor: "transparent",
                }}
              />
            ) : null}
            {columnIndex < props.columns.length - 1 ? (
              <ColumnDivider
                testID={`col-divider-${column.key}`}
                hovered={hover.read}
              />
            ) : null}
          </View>
        );
      })}
      {dragKey() && dropBoundary() >= 0 ? (
        <View
          style={{
            pointerEvents: "none",
            position: "absolute",
            top: 0,
            bottom: 0,
            left: boundaryX() - 1,
            width: 2,
            backgroundColor: ui().accent,
          }}
        />
      ) : null}
      {dragKey() && dragColumn() && dragOriginX() >= 0 ? (
        <Overlay>
          <View
            testID="col-drag-ghost"
            style={{
              pointerEvents: "none",
              position: "absolute",
              left: dragOriginX() + dragDx(),
              top: dragOriginY() + dragDy(),
              width: Math.max(60, dragWidth()),
              height: 34,
              flexDirection: "row",
              alignItems: "center",
              gap: 4,
              paddingLeft: 8,
              paddingRight: 8,
              borderRadius: 6,
              borderWidth: 1,
              borderColor: ui().accent,
              backgroundColor: ui().card,
              boxShadow: [{ x: 0, y: 4, blur: 12, color: "#00000040" }],
              opacity: 0.96,
            }}
          >
            <Text
              style={{
                fontFamily: uiFont(),
                letterSpacing: tracking(),
                fontSize: fs(12),
                fontWeight: "600",
                color: ui().text,
                numberOfLines: 1,
                textOverflow: "ellipsis",
                flexShrink: 1,
                minWidth: 0,
              }}
            >
              {dragColumn()!.label}
            </Text>
            {props.sort === dragColumn()!.key ? (
              <Icon
                glyph={props.descending ? GLYPH.down : GLYPH.up}
                size={9}
                color={ui().muted}
              />
            ) : null}
          </View>
        </Overlay>
      ) : null}
      {resizingKey() ? (
        <View
          style={{
            pointerEvents: "none",
            position: "absolute",
            top: 0,
            bottom: 0,
            left: resizePreviewX() - 1,
            width: 2,
            backgroundColor: ui().accent,
          }}
        />
      ) : null}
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


/** The vertical rule between two header columns: neutral until hovered, then the accent. */
export function ColumnDivider(props: {
  hovered?: () => boolean;
  testID?: string;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        pointerEvents: "none",
        position: "absolute",
        right: 0,
        top: 0,
        bottom: 0,
        width: 1,
        backgroundColor: props.hovered?.() ? ui().accent : ui().border,
        ...motion(140),
      }}
    />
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
          ...motion(320),
        }}
      />
    </View>
  );
}

/** A toast pinned to the bottom of the window. */
export function Toast(props: { text: string; error: boolean }) {
  const enter = createMotion(
    animationsEnabled() ? { enter: "fadeInUp", duration: 180 } : {},
  );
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
        ...enter.style,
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
