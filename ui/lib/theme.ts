// Windows 11 Task Manager's palette: a light shell around white pages, one
// blue for emphasis and a heat wash for the resource columns. Dark mode keeps
// the same structure with its own ramp.

import { colorScheme } from "nsh";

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

/** The palette the current appearance draws with (reactive). */
export function ui(): Palette {
  return colorScheme() === "dark" ? DARK : LIGHT;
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
