// The app's text in the user's language. Keys are the English source text
// (that is how the tables in `locales/` were written), so a missing translation
// still shows English instead of a blank; `%{0}`, `%{1}`… are filled with the
// arguments an action returned, in the order Rust passed them.

import { locale } from "nsh";
import { availableLocales, setLocale, t } from "nsh/i18n";
import type { TranslationKey } from "nsh/i18n";

export { availableLocales, locale, setLocale, t };

/** A key written out by hand: `t("End task")`, checked against `locales/`. */
export type Key = TranslationKey;

const PARAM = /%\{(\d+)\}/g;

/** Fills `%{0}`, `%{1}`… from `args`; extra params are ignored. */
export function fill(template: string, args: (string | number)[]): string {
  return template.replace(PARAM, (_match, index: string) => {
    const value = args[Number(index)];
    return value === undefined ? "" : String(value);
  });
}

/**
 * The text of a key only known at run time: a `Failure` from Rust, or a
 * status Windows reported. A key no language has shows as written, and its
 * placeholders still fill.
 */
export function tr(key: string, ...args: (string | number)[]): string {
  const text = t(key as TranslationKey);
  const missing = `${locale()}.${key}`;
  return text === missing ? fill(key, args) : fill(text, args);
}

/** A status string from Windows, in the user's language when it is one we know. */
export function trStatus(status: string): string {
  return status ? tr(status) : "";
}

interface Language {
  tag: string;
  name: string;
}

/** Every language the app ships, by the name each speaks for itself. */
export const LANGUAGES: Language[] = [
  { tag: "en", name: "English" },
  { tag: "de", name: "Deutsch" },
  { tag: "es", name: "Español" },
  { tag: "fr", name: "Français" },
  { tag: "ja", name: "日本語" },
  { tag: "ko", name: "한국어" },
  { tag: "zh-CN", name: "简体中文" },
  { tag: "zh-TW", name: "繁體中文" },
];

/** The languages this build actually carries (from `locales/`). */
export function availableLanguages(): Language[] {
  const present = availableLocales();
  return LANGUAGES.filter((language) => present.includes(language.tag));
}

/**
 * The language name to show for a tag (`zh-CN` → 简体中文, and a regional tag
 * with no entry of its own falls back to its base language, `en-US` → English).
 */
export function languageName(tag: string): string {
  const exact = LANGUAGES.find((language) => language.tag === tag);
  if (exact) return exact.name;
  const base = LANGUAGES.find(
    (language) => language.tag === tag.split("-")[0],
  );
  return base?.name ?? tag;
}

/** `null` follows the system's language again. */
export function applyLocale(tag: string | null) {
  setLocale(tag);
}
