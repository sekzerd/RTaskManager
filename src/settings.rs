//! Persisted user settings (`%LOCALAPPDATA%\RTaskManager\settings.json`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub dark: bool,
    pub font_size: f32,
    /// Page opened on launch, stored by its language-independent id
    /// (e.g. "processes").
    pub start_page: String,
    /// Sampling interval in milliseconds.
    pub refresh_ms: u64,
    /// Index into `i18n::LANGUAGES`; 0 follows the system language.
    #[serde(default)]
    pub language: u32,
    /// 0 solid, 1 Mica, 2 Mica Alt, 3 blurred.
    #[serde(default)]
    pub backdrop: u8,
    #[serde(default = "default_font")]
    pub font_family: String,
    /// Body font weight (300/400/500/600).
    #[serde(default = "default_weight")]
    pub font_weight: f32,
    /// Keep a notification-area icon (and keep running when the window closes).
    #[serde(default)]
    pub tray: bool,
    /// Interface zoom percentage (50-200).
    #[serde(default = "default_zoom")]
    pub zoom: u32,
    /// Interface animations (rail flyout, page transitions, toasts).
    #[serde(default = "default_animations")]
    pub animations: bool,
    /// Column layout of every table, keyed by the table's stable id
    /// ("processes", "services", …). Missing tables use their default layout.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub columns: BTreeMap<String, ColumnPrefs>,
}

/// One table's column layout: display order, the sorted column and the widths
/// the user dragged.
///
/// Columns are stored by their stable id ("pid", "cpu", …) rather than by
/// index, so a layout survives a reordered column list in the code and an
/// interface language change. Unknown ids are ignored on load.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ColumnPrefs {
    /// Column ids in display order. Columns missing here keep their default
    /// place after the ones listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The sorted column id, or `None` when the table is unsorted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(default)]
    pub descending: bool,
    /// Column widths by id, as left by a resize drag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widths: Vec<(String, f32)>,
}

impl ColumnPrefs {
    pub fn is_empty(&self) -> bool {
        self.order.is_empty() && self.sort.is_none() && self.widths.is_empty()
    }

    pub fn width(&self, key: &str) -> Option<f32> {
        self.widths
            .iter()
            .find(|(id, _)| id == key)
            .map(|(_, width)| *width)
    }
}

fn default_zoom() -> u32 {
    100
}

fn default_animations() -> bool {
    true
}

fn default_weight() -> f32 {
    400.0
}

fn default_font() -> String {
    "Microsoft YaHei UI".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark: false,
            font_size: 13.0,
            start_page: "processes".to_string(),
            refresh_ms: 1000,
            language: 0,
            backdrop: 0,
            font_family: default_font(),
            font_weight: default_weight(),
            tray: false,
            zoom: default_zoom(),
            animations: default_animations(),
            columns: BTreeMap::new(),
        }
    }
}

pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("RTaskManager").join("settings.json"))
}

pub fn load() -> AppSettings {
    let Some(path) = config_path() else {
        return AppSettings::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    }
}

pub fn save(settings: &AppSettings) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_round_trip_through_json() {
        let mut settings = AppSettings::default();
        settings.columns.insert(
            "processes".to_string(),
            ColumnPrefs {
                order: vec!["cpu".to_string(), "name".to_string()],
                sort: Some("cpu".to_string()),
                descending: true,
                widths: vec![("name".to_string(), 300.)],
            },
        );
        let text = serde_json::to_string(&settings).unwrap();
        let back: AppSettings = serde_json::from_str(&text).unwrap();
        let prefs = back.columns.get("processes").unwrap();
        assert_eq!(prefs.order, ["cpu", "name"]);
        assert_eq!(prefs.sort.as_deref(), Some("cpu"));
        assert!(prefs.descending);
        assert_eq!(prefs.width("name"), Some(300.));
    }

    #[test]
    fn an_untouched_layout_is_not_written() {
        let settings = AppSettings::default();
        let text = serde_json::to_string(&settings).unwrap();
        assert!(!text.contains("columns"));
    }

    #[test]
    fn a_missing_columns_key_loads_as_default() {
        let text = r#"{"dark":true,"font_size":13.0,"start_page":"processes","refresh_ms":1000}"#;
        let settings: AppSettings = serde_json::from_str(text).unwrap();
        assert!(settings.columns.is_empty());
        assert!(settings.dark);
    }
}
