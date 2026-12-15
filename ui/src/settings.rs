//! The persisted app settings: appearance, accent, typography, start page,
//! sampling interval, language and animations. Stored as JSON under the
//! `settings` key in nsh's Storage and applied without a restart.

use nsh_core::prelude::*;
use nsh_core::storage::Storage;
use serde::{Deserialize, Serialize};

use crate::i18n;
use crate::nav::Page;
use crate::sys;
use crate::theme::{self, FontWidth};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `system`, `light` or `dark`.
    pub appearance: String,
    /// The accent's slug (`orange`, `blue`, ...).
    pub theme_color: String,
    /// A system family name, or `""` for the app's own Segoe UI Variable.
    pub font_family: String,
    /// Base body size in points, FONT_MIN..FONT_MAX.
    pub font_size: u32,
    pub font_weight: u16,
    pub font_width: String,
    pub start_page: String,
    pub interval: u64,
    pub replace_task_manager: bool,
    /// A language tag, or `None` to follow Windows.
    pub language: Option<String>,
    /// Fade hover and state changes, and animate movement.
    pub animations: bool,
    /// Interface zoom: `system` (Windows' own scale) or one of the
    /// percentages in `ZOOM_LEVELS`.
    pub zoom: String,
    /// Check GitHub in the background and install new versions automatically.
    pub auto_update: bool,
    /// Explicit update proxy URL; empty follows the system proxy.
    pub proxy: String,
    /// Optional prefix for GitHub download links (`https://ghfast.top/`).
    pub github_mirror: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: "system".to_owned(),
            theme_color: "orange".to_owned(),
            font_family: String::new(),
            font_size: theme::FONT_BASE as u32,
            font_weight: 400,
            font_width: "standard".to_owned(),
            start_page: "processes".to_owned(),
            interval: 1000,
            replace_task_manager: false,
            language: None,
            animations: true,
            zoom: "system".to_owned(),
            auto_update: true,
            proxy: String::new(),
            github_mirror: String::new(),
        }
    }
}

/// The interface zoom levels offered in Settings, in percent.
pub const ZOOM_LEVELS: [&str; 6] = ["50", "75", "100", "125", "150", "200"];

/// The scale factor for a stored zoom value; `system` and unknown values
/// render at 100 % because nsh already follows the display's DPI scale.
pub fn zoom_scale_for(zoom: &str) -> f32 {
    match zoom {
        "50" => 0.5,
        "75" => 0.75,
        "100" => 1.0,
        "125" => 1.25,
        "150" => 1.5,
        "200" => 2.0,
        _ => 1.0,
    }
}

/// The live interface scale factor from the settings.
pub fn zoom_scale() -> f32 {
    zoom_scale_for(&settings().get().zoom)
}

impl Settings {
    fn sanitize(&mut self) {
        if !matches!(self.appearance.as_str(), "system" | "light" | "dark") {
            self.appearance = "system".to_owned();
        }
        if theme::is_theme_color(&self.theme_color).is_none() {
            self.theme_color = "orange".to_owned();
        }
        self.font_size = theme::clamp_font_size(self.font_size as f32) as u32;
        if !theme::is_font_weight(self.font_weight) {
            self.font_weight = 400;
        }
        if FontWidth::from_slug(&self.font_width).is_none() {
            self.font_width = "standard".to_owned();
        }
        if Page::from_id(&self.start_page).is_none() {
            self.start_page = "processes".to_owned();
        }
        if self.interval < 250 {
            self.interval = 1000;
        }
        if self.zoom != "system" && !ZOOM_LEVELS.contains(&self.zoom.as_str()) {
            self.zoom = "system".to_owned();
        }
        self.proxy = self.proxy.trim().to_owned();
        self.github_mirror = self.github_mirror.trim().to_owned();
    }

    pub fn start_page(&self) -> Page {
        Page::from_id(&self.start_page).unwrap_or(Page::Processes)
    }

    pub fn theme_color(&self) -> theme::ThemeColor {
        theme::is_theme_color(&self.theme_color).unwrap_or_default()
    }

    pub fn font_width(&self) -> FontWidth {
        FontWidth::from_slug(&self.font_width).unwrap_or_default()
    }

    pub fn load() -> Settings {
        let mut settings = Storage::get_item("settings")
            .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
            .unwrap_or_default();
        settings.sanitize();
        settings
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string(self) {
            let _ = Storage::set_item("settings", json);
        }
    }
}

pub fn settings() -> Signal<Settings> {
    global::<Settings>()
}

/// Applies `settings` to the sampler and the whole interface, and persists it.
pub fn update(next: Settings) {
    settings().set(next.clone());
    apply(&next);
    next.save();
}

/// Persists a setting that only the updater reads (proxy, mirror, automatic
/// updates) without re-applying the theme and locale on every keystroke.
pub fn update_quiet(next: Settings) {
    settings().set(next.clone());
    next.save();
}

pub fn change_quiet(f: impl FnOnce(&mut Settings)) {
    let mut next = settings().get();
    f(&mut next);
    update_quiet(next);
}

/// Applies every setting to the live app.
pub fn apply(settings: &Settings) {
    sys::set_interval(settings.interval);
    nsh_core::prelude::set_color_scheme(match settings.appearance.as_str() {
        "dark" => Appearance::Dark,
        "light" => Appearance::Light,
        _ => Appearance::System,
    });
    theme::set_theme_color(settings.theme_color());
    theme::set_animations(settings.animations);
    theme::set_font_family(&settings.font_family);
    theme::set_font_size(settings.font_size as f32);
    theme::set_font_weight(settings.font_weight);
    theme::set_font_width(settings.font_width());
    i18n::apply_locale(settings.language.as_deref());
}
