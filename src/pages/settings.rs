//! Settings page: label/description rows with the same control placement as
//! KTaskManager's settings (theme switch, typography choices, backdrop, etc.).
//!
//! Choices use real dropdowns (`Select`) rather than click-to-cycle labels.
//! Every dropdown owns a `SelectState` on `TaskManager`, and `Choice::title`
//! resolves through `i18n::tr` at paint time, so switching the interface
//! language relabels the lists without rebuilding them.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon, Size, Sizable as _,
    button::{Button, ButtonVariants as _},
    searchable_list::{SearchableListItem, SearchableVec},
    select::{Select, SelectState},
    switch::Switch,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{Page, TaskManager};
use crate::i18n::{self, Language};
use crate::z::zp;

/// One entry of a settings dropdown: a stable value plus the text to draw.
///
/// `label` is an English source key when `literal` is false; font families and
/// language endonyms are shown as-is.
#[derive(Clone, PartialEq)]
pub(crate) struct Choice {
    value: String,
    label: &'static str,
    literal: bool,
}

impl Choice {
    fn tr(value: impl Into<String>, key: &'static str) -> Self {
        Self {
            value: value.into(),
            label: key,
            literal: false,
        }
    }

    fn literal(value: impl Into<String>, label: &'static str) -> Self {
        Self {
            value: value.into(),
            label,
            literal: true,
        }
    }
}

impl SearchableListItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        if self.literal {
            SharedString::from(self.label)
        } else {
            SharedString::from(i18n::tr(self.label))
        }
    }

    fn value(&self) -> &String {
        &self.value
    }
}

pub(crate) type SettingSelect = Entity<SelectState<SearchableVec<Choice>>>;

/// Which setting a dropdown edits.
#[derive(Clone, Copy)]
pub(crate) enum Setting {
    Language,
    Font,
    Weight,
    Backdrop,
    StartPage,
    Speed,
    Zoom,
}

pub(crate) fn build_select(
    items: Vec<Choice>,
    selected: usize,
    window: &mut Window,
    cx: &mut App,
) -> SettingSelect {
    let index = (!items.is_empty())
        .then(|| gpui_kit::component::IndexPath::new(selected.min(items.len() - 1)));
    cx.new(|cx| SelectState::new(SearchableVec::new(items), index, window, cx))
}

pub(crate) fn language_choices() -> Vec<Choice> {
    i18n::LANGUAGES
        .iter()
        .enumerate()
        .map(|(index, language)| {
            if *language == Language::System {
                Choice::tr(index.to_string(), "Follow system")
            } else {
                Choice::literal(index.to_string(), i18n::language_name(*language))
            }
        })
        .collect()
}

pub(crate) fn font_choices() -> Vec<Choice> {
    crate::app::FONTS
        .iter()
        .map(|font| Choice::literal(*font, font))
        .collect()
}

pub(crate) fn weight_choices() -> Vec<Choice> {
    [300u32, 400, 500, 600]
        .into_iter()
        .map(|weight| {
            let key = match weight {
                300 => "Light (300)",
                500 => "Medium (500)",
                600 => "Semibold (600)",
                _ => "Regular (400)",
            };
            Choice::tr(weight.to_string(), key)
        })
        .collect()
}

pub(crate) fn backdrop_choices() -> Vec<Choice> {
    [(0, "Solid"), (1, "Mica"), (2, "Mica Alt"), (3, "Blurred")]
        .into_iter()
        .map(|(value, key)| Choice::tr(value.to_string(), key))
        .collect()
}

pub(crate) fn page_choices() -> Vec<Choice> {
    Page::ALL
        .into_iter()
        .map(|page| Choice::tr(page.id(), page.label_key()))
        .collect()
}

pub(crate) fn zoom_choices() -> Vec<Choice> {
    const LABELS: [&str; 7] = ["50%", "75%", "100%", "125%", "150%", "175%", "200%"];
    crate::z::ZOOM_STEPS
        .iter()
        .zip(LABELS)
        .map(|(percent, label)| Choice::literal(format!("{percent}%"), label))
        .collect()
}

pub(crate) fn zoom_select_index(percent: u32) -> usize {
    crate::z::ZOOM_STEPS
        .iter()
        .position(|step| *step == percent)
        .unwrap_or(2)
}

pub(crate) fn speed_choices() -> Vec<Choice> {
    [
        (500u64, "High (0.5 s)"),
        (1000, "Normal (1 s)"),
        (2000, "Low (2 s)"),
    ]
    .into_iter()
    .map(|(value, key)| Choice::tr(value.to_string(), key))
    .collect()
}

pub(crate) fn weight_select_index(weight: f32) -> usize {
    match weight as u32 {
        300 => 0,
        500 => 2,
        600 => 3,
        _ => 1,
    }
}

pub(crate) fn backdrop_select_index(backdrop: u8) -> usize {
    backdrop.min(3) as usize
}

pub(crate) fn page_select_index(page: Page) -> usize {
    Page::ALL.iter().position(|p| *p == page).unwrap_or(0)
}

pub(crate) fn speed_select_index(ms: u64) -> usize {
    match ms {
        500 => 0,
        2000 => 2,
        _ => 1,
    }
}

pub(crate) fn font_select_index(font: &str) -> usize {
    crate::app::FONTS
        .iter()
        .position(|f| *f == font)
        .unwrap_or(0)
}

impl TaskManager {
    /// Route a dropdown confirmation to the matching setter.
    pub(crate) fn apply_setting(
        &mut self,
        setting: Setting,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match setting {
            Setting::Language => {
                let index: usize = value.parse().unwrap_or(0);
                self.set_language(Language::from_index(index), window, cx);
            }
            Setting::Font => self.set_font_family(value, cx),
            Setting::Weight => self.set_font_weight(value.parse().unwrap_or(400.0), cx),
            Setting::Backdrop => self.set_backdrop(value.parse().unwrap_or(0), window, cx),
            Setting::StartPage => self.set_start_page(Page::from_label(&value), cx),
            Setting::Speed => self.set_refresh_ms(value.parse().unwrap_or(1000), cx),
            Setting::Zoom => self.set_zoom(value.trim_end_matches('%').parse().unwrap_or(100), window, cx),
        }
    }

    fn setting_row(
        theme: &gpui_kit::component::Theme,
        title: &str,
        description: &str,
        control: impl IntoElement,
    ) -> impl IntoElement {
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_6()
            .py_4()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().text_size(zp(13.5)).child(title.to_string()))
                    .child(
                        div()
                            .text_size(zp(11.5))
                            .text_color(theme.muted_foreground)
                            .child(description.to_string()),
                    ),
            )
            .child(
                div()
                    .w(zp(232.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(control),
            )
    }

    /// One group of settings rows in a rounded card, the way Windows 11
    /// Settings groups them: a small caption above, hairline separators and a
    /// single surface instead of one very long bare list.
    fn setting_section(
        theme: &gpui_kit::component::Theme,
        title: &str,
        rows: Vec<AnyElement>,
    ) -> impl IntoElement {
        let mut children: Vec<AnyElement> = Vec::new();
        for (ix, row) in rows.into_iter().enumerate() {
            if ix > 0 {
                children.push(
                    div()
                        .h(zp(1.))
                        .w_full()
                        .bg(theme.border.opacity(0.65))
                        .into_any_element(),
                );
            }
            children.push(row);
        }
        v_flex()
            .w_full()
            .gap_2()
            .mb_5()
            .child(
                div()
                    .text_size(zp(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(title.to_string()),
            )
            .child(
                v_flex()
                    .w_full()
                    .px_4()
                    .rounded(zp(10.))
                    .border_1()
                    .border_color(theme.border.opacity(0.7))
                    .bg(theme.background.opacity(0.7))
                    .children(children),
            )
    }

    fn setting_select(id: &'static str, state: &SettingSelect) -> impl IntoElement {
        Select::new(state)
            .id(id)
            .with_size(Size::Small)
            .w(zp(220.))
    }

    pub(crate) fn render_settings(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let dark = self.dark;
        let font_size = self.font_size;
        let replaced = crate::win::task_manager_replaced();
        let tray = self.settings.tray;
        let language = self.language_select.clone();
        let font = self.font_select.clone();
        let weight = self.weight_select.clone();
        let backdrop = self.backdrop_select.clone();
        let start_page = self.start_page_select.clone();
        let speed = self.speed_select.clone();
        let zoom = self.zoom_select.clone();
        let animations = self.settings.animations;

        let appearance = vec![
            Self::setting_row(
                &theme,
                i18n::tr("Language"),
                i18n::tr("Interface display language; follows the system by default"),
                Self::setting_select("settings-language", &language),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("App theme"),
                i18n::tr("Switch between light and dark Fluent 2 themes"),
                Switch::new("settings-dark")
                    .checked(dark)
                    .on_click(cx.listener(|this, value: &bool, _, cx| {
                        if *value != this.dark {
                            this.toggle_theme(cx);
                        }
                    })),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Interface font"),
                i18n::tr("Choose an installed system font; text without an explicit font uses it"),
                Self::setting_select("settings-font", &font),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Font size"),
                i18n::tr("Base body text size (9-28); affects tables and description text"),
                h_flex()
                    .w(zp(196.))
                    .h(zp(32.))
                    .px_2()
                    .gap_1()
                    .justify_between()
                    .items_center()
                    .rounded(zp(6.))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.tokens.table)
                    .child(div().text_size(zp(12.)).child(format!("{font_size:.0}")))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .id("font-down")
                                    .px_2()
                                    .cursor_pointer()
                                    .hover(|d| d.bg(theme.foreground.opacity(0.08)))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        this.set_font_size(this.font_size - 1.0, cx);
                                    }))
                                    .child(
                                        Icon::new(IconName::ChevronDown)
                                            .size(zp(11.))
                                            .text_color(theme.muted_foreground),
                                    ),
                            )
                            .child(
                                div()
                                    .id("font-up")
                                    .px_2()
                                    .cursor_pointer()
                                    .hover(|d| d.bg(theme.foreground.opacity(0.08)))
                                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                        this.set_font_size(this.font_size + 1.0, cx);
                                    }))
                                    .child(
                                        Icon::new(IconName::ChevronUp)
                                            .size(zp(11.))
                                            .text_color(theme.muted_foreground),
                                    ),
                            ),
                    ),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Font weight"),
                i18n::tr("Set the regular body weight; headings and emphasis keep their hierarchy"),
                Self::setting_select("settings-weight", &weight),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Window backdrop"),
                i18n::tr("Adjust Windows 11 native Mica and solid background effects"),
                Self::setting_select("settings-backdrop", &backdrop),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Page zoom"),
                i18n::tr("Scale the whole interface from 50% to 200%"),
                Self::setting_select("settings-zoom", &zoom),
            )
            .into_any_element(),
        ];

        let behavior = vec![
            Self::setting_row(
                &theme,
                i18n::tr("Default start page"),
                i18n::tr("Page opened by default when Task Manager starts"),
                Self::setting_select("start-page", &start_page),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Real-time update speed"),
                i18n::tr("Live data sampling interval"),
                Self::setting_select("refresh-speed", &speed),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Animations"),
                i18n::tr("Animate the navigation flyout, page changes and notifications"),
                Switch::new("settings-animations")
                    .checked(animations)
                    .on_click(cx.listener(|this, value: &bool, _, cx| {
                        this.set_animations(*value, cx);
                    })),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("Keep running in the notification area"),
                i18n::tr("Show a tray icon so the app keeps running when its window is closed"),
                Switch::new("settings-tray")
                    .checked(tray)
                    .on_click(cx.listener(|this, value: &bool, _, cx| {
                        this.set_tray(*value, cx);
                    })),
            )
            .into_any_element(),
        ];

        let system = vec![
            Self::setting_row(
                &theme,
                i18n::tr("Open Task Manager"),
                i18n::tr("Start the system Task Manager"),
                Button::new("settings-open-taskmgr")
                    .label(i18n::tr("Open"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_native_task_manager(cx))),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                if replaced {
                    i18n::tr("Restore Task Manager")
                } else {
                    i18n::tr("Replace Task Manager")
                },
                i18n::tr("Use this app when Task Manager is opened (needs administrator rights)"),
                Button::new("settings-replace-taskmgr")
                    .label(if replaced {
                        i18n::tr("Restore")
                    } else {
                        i18n::tr("Replace")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_task_manager_replacement(!replaced, cx)
                    })),
            )
            .into_any_element(),
            Self::setting_row(
                &theme,
                i18n::tr("About RTaskManager"),
                i18n::tr("Show the version, check GitHub for updates and open the release page"),
                Button::new("settings-about")
                    .label(i18n::tr("View details"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.about_open = true;
                        cx.notify();
                    })),
            )
            .into_any_element(),
        ];

        v_flex()
            .id("settings-scroll")
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .px_6()
            .py_5()
            .gap_0()
            .child(
                div()
                    .text_size(zp(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .pb_5()
                    .child(i18n::tr("Settings")),
            )
            .child(Self::setting_section(
                &theme,
                i18n::tr("Appearance"),
                appearance,
            ))
            .child(Self::setting_section(&theme, i18n::tr("Behavior"), behavior))
            .child(Self::setting_section(&theme, i18n::tr("System"), system))
    }
}
