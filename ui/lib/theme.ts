// Windows 11 Task Manager's palette: a light shell around white pages, one
// accent color for emphasis and a heat wash for the resource columns. Dark
// mode keeps the same structure with its own ramp. The accent is the user's
// choice among `THEME_COLORS`; selection and heat are mixed from it so every
// page follows the same one color.

import { colorScheme, reduceMotion, signal } from "nsh";

export interface Palette {
  dark: boolean;
  shell: string;
  page: string;
  card: string;
  border: string;
  text: string;
  muted: string;
  subtle: string;
  hover: string;
  selected: string;
  accent: string;
  accentText: string;
  heat: string;
  railActive: string;
  danger: string;
}

const LIGHT: Palette = {
  dark: false,
  shell: "#F3F3F3",
  page: "#FFFFFF",
  card: "#FBFBFB",
  border: "#E3E3E3",
  text: "#1A1A1A",
  muted: "#5F5F5F",
  subtle: "#F7F7F7",
  hover: "#F2F2F2",
  selected: "#E5F3FC",
  accent: "#0067C0",
  accentText: "#FFFFFF",
  heat: "#D8F0FE",
  railActive: "#0067C0",
  danger: "#C42B1C",
};

const DARK: Palette = {
  dark: true,
  shell: "#202020",
  page: "#272727",
  card: "#2E2E2E",
  border: "#3C3C3C",
  text: "#FFFFFF",
  muted: "#B4B4B4",
  subtle: "#2D2D2D",
  hover: "#333333",
  selected: "#17364A",
  accent: "#4CC2FF",
  accentText: "#00243F",
  heat: "#0E3B58",
  railActive: "#4CC2FF",
  danger: "#FF99A4",
};

export type ThemeColor =
  | "blue"
  | "teal"
  | "green"
  | "purple"
  | "pink"
  | "orange"
  | "red";

export interface ThemeColorOption {
  id: ThemeColor;
  /** English source text; the UI translates it with `t()`. */
  label: string;
  /** The accent in the light appearance. */
  light: string;
  /** The accent in the dark appearance. */
  dark: string;
}

/** The seven accents Settings offers, default first. */
export const THEME_COLORS: ThemeColorOption[] = [
  { id: "orange", label: "Orange", light: "#CA5010", dark: "#FFA364" },
  { id: "blue", label: "Blue", light: "#0067C0", dark: "#4CC2FF" },
  { id: "teal", label: "Teal", light: "#038387", dark: "#4ED6D6" },
  { id: "green", label: "Green", light: "#107C10", dark: "#6CCB5F" },
  { id: "purple", label: "Purple", light: "#8764B8", dark: "#C3A6F0" },
  { id: "pink", label: "Pink", light: "#C239B3", dark: "#EE9BE6" },
  { id: "red", label: "Red", light: "#C42B1C", dark: "#FF8B84" },
];

/** The accent the window draws with; Settings owns and persists it. */
export const themeColor = signal<ThemeColor>("orange");

/* ---------------------------------------------------------------- motion */

/** Whether hover, state changes and movement animate; Settings owns it. */
export const animationsEnabled = signal(true);

export function setAnimations(enabled: boolean) {
  animationsEnabled.set(enabled);
}

/**
 * Transition styles shared by every interactive view: colour, opacity,
 * borders and transforms ease when their state changes. Empty when the
 * user turned animations off (or Windows asks for reduced motion).
 */
export function motion(ms = 160, property = "all") {
  if (!animationsEnabled() || reduceMotion()) return {};
  return {
    transitionProperty: property,
    transitionDuration: `${ms}ms` as `${number}ms`,
    transitionTimingFunction: "ease-out" as const,
  };
}

/** The colour-changing properties only, for cells whose width must follow a drag directly. */
export const COLOR_MOTION = "background-color, border-color, color, opacity";

/* ---------------------------------------------------------------- typography */

export type FontWeightSetting = 300 | 400 | 500 | 600;
export type FontWidth = "narrow" | "standard" | "wide";

/** Base body size in points the app was designed at. */
export const FONT_BASE = 13;
export const FONT_MIN = 9;
export const FONT_MAX = 28;

export const FONT_WEIGHTS: { value: FontWeightSetting; label: string }[] = [
  { value: 300, label: "Light (300)" },
  { value: 400, label: "Regular (400)" },
  { value: 500, label: "Medium (500)" },
  { value: 600, label: "Semibold (600)" },
];

export const FONT_WIDTHS: { id: FontWidth; label: string; spacing: number }[] = [
  { id: "narrow", label: "Narrow", spacing: -0.4 },
  { id: "standard", label: "Standard", spacing: 0 },
  { id: "wide", label: "Wide", spacing: 0.6 },
];

/** `""` follows the app's own Segoe UI Variable; otherwise a system family. */
export const fontFamily = signal<string>("");
/** The base body size in points (FONT_MIN..FONT_MAX); every text scales with it. */
export const fontSize = signal<number>(FONT_BASE);
/** The regular body weight; headings and emphasis keep their own weights. */
export const fontWeight = signal<FontWeightSetting>(400);
/** Letter spacing: narrow, standard or wide. */
export const fontWidth = signal<FontWidth>("standard");

export function isFontWeight(value: unknown): value is FontWeightSetting {
  return FONT_WEIGHTS.some((option) => option.value === value);
}

export function isFontWidth(value: unknown): value is FontWidth {
  return FONT_WIDTHS.some((option) => option.id === value);
}

export function clampFontSize(value: unknown): number {
  const size = typeof value === "number" && Number.isFinite(value) ? value : FONT_BASE;
  return Math.min(FONT_MAX, Math.max(FONT_MIN, Math.round(size)));
}

export function setFontFamily(family: string) {
  fontFamily.set(family.trim());
}

export function setFontSize(size: number) {
  fontSize.set(clampFontSize(size));
}

export function setFontWeight(weight: FontWeightSetting) {
  fontWeight.set(isFontWeight(weight) ? weight : 400);
}

export function setFontWidth(width: FontWidth) {
  fontWidth.set(isFontWidth(width) ? width : "standard");
}

/** The regular body weight the user chose. */
export function bodyWeight(): FontWeightSetting {
  return fontWeight();
}

/** A designed point size scaled by the user's font-size setting. */
export function fs(size: number): number {
  return Math.round((size * fontSize()) / FONT_BASE * 10) / 10;
}

/** The family every text draws in: the chosen system family, or none for the
 * app's own Segoe UI Variable. */
export function uiFont(): string | undefined {
  return fontFamily() || undefined;
}

/** The family the app mark draws in, following the chosen interface font. */
export function displayFont(): string {
  return fontFamily() || FONT_DISPLAY;
}

/** Letter spacing in points for the current font-width setting. */
export function tracking(): number {
  return FONT_WIDTHS.find((option) => option.id === fontWidth())?.spacing ?? 0;
}

/** Applies a new accent to every page at once (reactive). */
export function setThemeColor(color: ThemeColor) {
  themeColor.set(isThemeColor(color) ? color : "orange");
}

export function isThemeColor(value: unknown): value is ThemeColor {
  return THEME_COLORS.some((option) => option.id === value);
}

function palette(option: ThemeColorOption, dark: boolean): Palette {
  const base = dark ? DARK : LIGHT;
  const accent = dark ? option.dark : option.light;
  return {
    ...base,
    accent,
    accentText: dark ? wash("#000000", accent, 0.12) : "#FFFFFF",
    railActive: accent,
    selected: wash(base.page, accent, dark ? 0.22 : 0.1),
    heat: wash(base.page, accent, dark ? 0.3 : 0.18),
  };
}

/** The palette the current appearance and accent draw with (reactive). */
export function ui(): Palette {
  const option =
    THEME_COLORS.find((candidate) => candidate.id === themeColor()) ??
    THEME_COLORS[0];
  return palette(option, colorScheme() === "dark");
}

export const FONT = "Segoe UI Variable Text";
export const FONT_DISPLAY = "Segoe UI Variable Display";
export const FONT_ICON = "Segoe Fluent Icons";

/** Mix `color` into `base` by `amount` (0..1), for the heat wash. */
export function wash(base: string, color: string, amount: number): string {
  const parse = (value: string) => {
    const hex = value.replace("#", "");
    return [
      parseInt(hex.slice(0, 2), 16),
      parseInt(hex.slice(2, 4), 16),
      parseInt(hex.slice(4, 6), 16),
    ];
  };
  const a = parse(base);
  const b = parse(color);
  const mixed = a.map((channel, index) =>
    Math.round(channel + (b[index] - channel) * amount),
  );
  return `#${mixed.map((c) => c.toString(16).padStart(2, "0")).join("")}`;
}
