//! Persisted user settings (`%LOCALAPPDATA%\RTaskManager\settings.json`).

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
