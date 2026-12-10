//! Persisted user settings (`%LOCALAPPDATA%\RTaskManager\settings.json`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub dark: bool,
    pub font_size: f32,
    /// Page opened on launch, stored by its rail label (e.g. "进程").
    pub start_page: String,
    /// Sampling interval in milliseconds.
    pub refresh_ms: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark: false,
            font_size: 13.0,
            start_page: "进程".to_string(),
            refresh_ms: 1000,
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
