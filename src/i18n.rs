//! Runtime internationalisation, modelled on KTaskManager's `ktm::i18n`.
//!
//! The English source text is the lookup key: `tr("Processes")` returns either
//! "Processes" (English) or the translation of the active language. The tables
//! live in `locales/<tag>.json` and are embedded into the binary, so no files
//! have to ship next to the executable.
//!
//! Nothing in this module (or anywhere else under `src/`) may contain a
//! literal translated string: all non-English text belongs to the locale files.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// One of the eight interface languages, or `System` to follow the OS.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    System = 0,
    English,
    ChineseSimplified,
    ChineseTraditional,
    Japanese,
    Korean,
    French,
    German,
    Spanish,
}

/// Selectable entries, including `System`.
pub const LANGUAGES: [Language; 9] = [
    Language::System,
    Language::English,
    Language::ChineseSimplified,
    Language::ChineseTraditional,
    Language::Japanese,
    Language::Korean,
    Language::French,
    Language::German,
    Language::Spanish,
];

/// Embedded locale tables, in `Language` order minus `System`.
const RAW: [&str; 7] = [
    include_str!("../locales/zh-CN.json"),
    include_str!("../locales/zh-TW.json"),
    include_str!("../locales/ja.json"),
    include_str!("../locales/ko.json"),
    include_str!("../locales/fr.json"),
    include_str!("../locales/de.json"),
    include_str!("../locales/es.json"),
];

impl Language {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(index: usize) -> Self {
        LANGUAGES
            .get(index)
            .copied()
            .unwrap_or(Language::English)
    }

    /// Name of the language written in the language itself.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::System => tr("Follow system"),
            Language::English => "English",
            other => table_for(other).native,
        }
    }

    fn has_table(self) -> bool {
        !matches!(self, Language::System | Language::English)
    }

    /// Index into `RAW`: the tables start at `ChineseSimplified`, while
    /// `System` and `English` have none.
    fn table_index(self) -> usize {
        debug_assert!(self.has_table(), "no table for {self:?}");
        self.index() - 2
    }
}

struct Table {
    map: HashMap<&'static str, &'static str>,
    native: &'static str,
}

static TABLES: [OnceLock<Table>; 7] = [const { OnceLock::new() }; 7];

static CURRENT: AtomicU8 = AtomicU8::new(Language::System as u8);

fn parsed(index: usize) -> &'static Table {
    TABLES[index].get_or_init(|| Table::load(RAW[index]))
}

impl Table {
    fn load(raw: &'static str) -> Table {
        // The tables are generated, flat objects: key -> translation. Leaking
        // them once per language keeps `tr` allocation-free afterwards.
        let mut map: HashMap<&'static str, &'static str> = HashMap::new();
        let mut native = "";
        if let Ok(serde_json::Value::Object(object)) =
            serde_json::from_str::<serde_json::Value>(raw)
        {
            for (key, value) in object {
                let Some(text) = value.as_str() else {
                    continue;
                };
                if key == "_native_name" {
                    native = leak(text);
                    continue;
                }
                map.insert(leak(&key), leak(text));
            }
        }
        Table { map, native }
    }
}

fn leak(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

/// The active table; only call with a language that has one.
fn table_for(language: Language) -> &'static Table {
    parsed(language.table_index())
}

/// Language inferred from the Windows UI language; never returns `System`.
#[cfg(windows)]
pub fn system_language() -> Language {
    let langid = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    let primary = langid & 0x03ff;
    let sub = langid >> 10;
    match primary {
        0x04 => match sub {
            // Traditional: Taiwan (0x01), Hong Kong (0x03), Macau (0x05).
            0x01 | 0x03 | 0x05 => Language::ChineseTraditional,
            _ => Language::ChineseSimplified,
        },
        0x11 => Language::Japanese,
        0x12 => Language::Korean,
        0x0c => Language::French,
        0x07 => Language::German,
        0x0a => Language::Spanish,
        _ => Language::English,
    }
}

#[cfg(not(windows))]
pub fn system_language() -> Language {
    Language::English
}

/// Resolve `System` to a concrete language.
pub fn effective(language: Language) -> Language {
    match language {
        Language::System => system_language(),
        other => other,
    }
}

/// Set the active language; `System` follows the OS.
pub fn set_language(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

/// The concrete language in use right now.
pub fn language() -> Language {
    effective(Language::from_index(CURRENT.load(Ordering::Relaxed) as usize))
}

/// Translate a static key. Missing keys fall back to the key itself.
pub fn tr(key: &'static str) -> &'static str {
    let current = language();
    if !current.has_table() {
        return key;
    }
    table_for(current).map.get(key).copied().unwrap_or(key)
}

/// Translate a key that is only known at runtime (status labels read back from
/// a snapshot, for example). Falls back to the key itself.
pub fn tr_owned(key: &str) -> String {
    let current = language();
    if !current.has_table() {
        return key.to_owned();
    }
    table_for(current)
        .map
        .get(key)
        .map(|text| (*text).to_owned())
        .unwrap_or_else(|| key.to_owned())
}

/// Translate `key` and fill its `{}` placeholders in order.
pub fn tr_args(key: &'static str, args: &[&str]) -> String {
    fill(tr(key), args)
}

fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    let mut used = 0;
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        if let Some(arg) = args.get(used) {
            out.push_str(arg);
        }
        used += 1;
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// A language name for the language picker: the active language for `System`,
/// otherwise the language's own name.
pub fn language_name(language: Language) -> &'static str {
    language.native_name()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `set_language` writes global state, and the test harness runs tests in
    /// parallel: without this lock one test can switch the language while
    /// another is asserting on it (the placeholder test saw a translated
    /// count instead of its English template).
    static LANGUAGE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn keys_of(index: usize) -> Vec<&'static str> {
        let mut keys: Vec<&'static str> = parsed(index).map.keys().copied().collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn every_table_has_the_same_keys() {
        let reference = keys_of(0);
        for index in 1..RAW.len() {
            assert_eq!(reference, keys_of(index), "locale {} differs", index);
        }
    }

    #[test]
    fn every_entry_is_translated() {
        for index in 0..RAW.len() {
            let table = parsed(index);
            for (key, value) in &table.map {
                assert!(!value.is_empty(), "empty translation for {key:?}");
                assert_eq!(
                    key.matches("{}").count(),
                    value.matches("{}").count(),
                    "placeholder mismatch for {key:?}"
                );
            }
            assert!(!table.native.is_empty());
        }
    }

    #[test]
    fn english_returns_the_key_and_tables_translate() {
        let _guard = LANGUAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_language(Language::English);
        assert_eq!(tr("Processes"), "Processes");

        set_language(Language::ChineseSimplified);
        assert_ne!(tr("Processes"), "Processes");
        assert_eq!(tr("!missing key"), "!missing key");

        set_language(Language::System);
    }

    #[test]
    fn placeholders_are_replaced_in_order() {
        let _guard = LANGUAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_language(Language::English);
        assert_eq!(tr_args("Started: {}", &["cmd.exe"]), "Started: cmd.exe");
        assert_eq!(tr_args("{} processes", &["12"]), "12 processes");
        assert_eq!(tr_args("!no placeholders", &[]), "!no placeholders");
    }

    /// Every key used at a call site must exist in every table, otherwise the
    /// UI silently falls back to English. Keys starting with `!` are test-only.
    #[test]
    fn every_key_used_in_the_sources_is_translated() {
        fn keys_in(text: &str) -> Vec<String> {
            let bytes = text.as_bytes();
            let mut out = Vec::new();
            for pattern in ["tr(\"", "tr_args(\"", "label(\""] {
                let mut from = 0;
                while let Some(at) = text[from..].find(pattern) {
                    let start = from + at + pattern.len();
                    let mut end = start;
                    while end < bytes.len() && bytes[end] != b'"' {
                        end += if bytes[end] == b'\\' { 2 } else { 1 };
                    }
                    out.push(text[start..end].to_string());
                    from = end;
                }
            }
            out
        }

        fn walk(dir: &std::path::Path, keys: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("read src") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    walk(&path, keys);
                } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                    keys.extend(keys_in(&std::fs::read_to_string(&path).expect("read source")));
                }
            }
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut keys = Vec::new();
        walk(&root, &mut keys);
        assert!(!keys.is_empty());

        let mut missing = Vec::new();
        for key in keys {
            if key.starts_with('!') || key.is_empty() {
                continue;
            }
            for index in 0..RAW.len() {
                if !parsed(index).map.contains_key(key.as_str()) {
                    missing.push(format!("{key:?} in locale {index}"));
                }
            }
        }
        assert!(missing.is_empty(), "untranslated keys: {missing:?}");
    }

    /// The UI source must not carry translated text: only `locales/*.json` may.
    #[test]
    fn sources_contain_no_cjk() {
        fn cjk(text: &str) -> Option<(usize, char)> {
            let mut line = 1;
            for ch in text.chars() {
                if ch == '\n' {
                    line += 1;
                }
                let code = ch as u32;
                let hit = (0x3000..=0x303f).contains(&code)   // CJK punctuation
                    || (0x3040..=0x30ff).contains(&code)      // kana
                    || (0x3400..=0x4dbf).contains(&code)      // CJK ext A
                    || (0x4e00..=0x9fff).contains(&code)      // CJK unified
                    || (0xac00..=0xd7af).contains(&code)      // hangul
                    || (0xf900..=0xfaff).contains(&code)      // compatibility ideographs
                    || (0xff00..=0xffef).contains(&code);     // fullwidth forms
                if hit {
                    return Some((line, ch));
                }
            }
            None
        }

        fn walk(dir: &std::path::Path, bad: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("read src") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    walk(&path, bad);
                    continue;
                }
                if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("read source");
                if let Some((line, ch)) = cjk(&text) {
                    bad.push(format!("{}:{line}: {ch}", path.display()));
                }
            }
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut bad = Vec::new();
        walk(&root, &mut bad);
        assert!(bad.is_empty(), "non-ASCII UI text in sources: {bad:?}");
    }
}
