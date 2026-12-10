//! Settings page: label/description rows with the same control placement as
//! KTaskManager's settings (theme switch, typography choices, backdrop, etc.).

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    button::Button,
    switch::Switch,
};
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n::{self, Language};

impl TaskManager {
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
            .border_b_1()
            .border_color(theme.border.opacity(0.6))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(div().text_size(px(14.)).child(title.to_string()))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.muted_foreground)
                            .child(description.to_string()),
                    ),
            )
            .child(div().flex_shrink_0().child(control))
    }

    fn dropdown_label(theme: &gpui_kit::component::Theme, text: &str) -> impl IntoElement {
        h_flex()
            .w(px(220.))
            .h(px(32.))
            .px_3()
            .justify_between()
            .items_center()
            .rounded(px(5.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary.opacity(0.35))
            .child(
                div()
                    .text_size(px(12.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(text.to_string()),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(12.))
                    .text_color(theme.muted_foreground),
            )
    }

    pub(crate) fn render_settings(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let dark = self.dark;
        let font_size = self.font_size;
        let start_page = self.start_page_label.clone();
        let language = Language::from_index(self.settings.language as usize);

        v_flex()
            .id("settings-scroll")
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .px_8()
            .py_5()
            .gap_0()
            .child(
                div()
                    .text_size(px(26.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .pb_4()
                    .child(i18n::tr("Settings")),
            )
            .child(Self::setting_row(
                &theme,
                i18n::tr("Language"),
                i18n::tr("Interface display language; follows the system by default"),
                div()
                    .id("settings-language")
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            let current = Language::from_index(this.settings.language as usize);
                            let index = current.index();
                            let next = Language::from_index((index + 1) % i18n::LANGUAGES.len());
                            this.set_language(next, window, cx);
                        }),
                    )
                    .child(Self::dropdown_label(&theme, i18n::language_name(language))),
            ))
            .child(Self::setting_row(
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
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("Interface font"),
                i18n::tr("Choose an installed system font; text without an explicit font uses it"),
                div()
                    .id("settings-font")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        let current = this.settings.font_family.clone();
                        let index = crate::app::FONTS
                            .iter()
                            .position(|f| *f == current)
                            .unwrap_or(0);
                        let next = crate::app::FONTS[(index + 1) % crate::app::FONTS.len()];
                        this.set_font_family(next.to_string(), cx);
                    }))
                    .child(Self::dropdown_label(&theme, &self.settings.font_family.clone())),
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("Font size"),
                i18n::tr("Base body text size (9-28); affects tables and description text"),
                h_flex()
                    .w(px(120.))
                    .h(px(32.))
                    .px_2()
                    .gap_1()
                    .justify_between()
                    .items_center()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(theme.border)
                    .child(div().text_size(px(12.)).child(format!("{font_size:.0}")))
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
                                            .size(px(11.))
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
                                            .size(px(11.))
                                            .text_color(theme.muted_foreground),
                                    ),
                            ),
                    ),
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("Font weight"),
                i18n::tr("Set the regular body weight; headings and emphasis keep their hierarchy"),
                div()
                    .id("settings-weight")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        let weight = match this.settings.font_weight as u32 {
                            300 => 400.0,
                            400 => 500.0,
                            500 => 600.0,
                            _ => 300.0,
                        };
                        this.set_font_weight(weight, cx);
                    }))
                    .child(Self::dropdown_label(
                        &theme,
                        match self.settings.font_weight as u32 {
                            300 => i18n::tr("Light (300)"),
                            500 => i18n::tr("Medium (500)"),
                            600 => i18n::tr("Semibold (600)"),
                            _ => i18n::tr("Regular (400)"),
                        },
                    )),
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("Window backdrop"),
                i18n::tr("Adjust Windows 11 native Mica and solid background effects"),
                div()
                    .id("settings-backdrop")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        let next = (this.settings.backdrop + 1) % 4;
                        this.set_backdrop(next, window, cx);
                    }))
                    .child(Self::dropdown_label(
                        &theme,
                        match self.settings.backdrop {
                            1 => i18n::tr("Mica"),
                            2 => i18n::tr("Mica Alt"),
                            3 => i18n::tr("Blurred"),
                            _ => i18n::tr("Solid"),
                        },
                    )),
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("Default start page"),
                i18n::tr("Page opened by default when Task Manager starts"),
                div()
                    .id("start-page")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        let current = crate::app::Page::from_label(&this.start_page_label);
                        let all = crate::app::Page::ALL;
                        let next = all
                            .iter()
                            .position(|p| *p == current)
                            .map(|i| all[(i + 1) % all.len()])
                            .unwrap_or(crate::app::Page::Processes);
                        this.set_start_page(next, cx);
                    }))
                    .child(Self::dropdown_label(&theme, &start_page)),
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("Real-time update speed"),
                i18n::tr("Live data sampling interval (click to cycle high / normal / low)"),
                div()
                    .id("refresh-speed")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        let next = match this.settings.refresh_ms {
                            500 => 1000,
                            1000 => 2000,
                            _ => 500,
                        };
                        this.set_refresh_ms(next, cx);
                    }))
                    .child(Self::dropdown_label(
                        &theme,
                        if self.settings.refresh_ms <= 500 {
                            i18n::tr("High (0.5 s)")
                        } else if self.settings.refresh_ms <= 1000 {
                            i18n::tr("Normal (1 s)")
                        } else {
                            i18n::tr("Low (2 s)")
                        },
                    )),
            ))
            .child(Self::setting_row(
                &theme,
                i18n::tr("About RTaskManager"),
                i18n::tr("A Windows task manager built with Rust + GPUI Kit, based on KTaskManager"),
                Button::new("settings-about")
                    .label(i18n::tr("View details"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.about_open = true;
                        cx.notify();
                    })),
            ))
    }
}
