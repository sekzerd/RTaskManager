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
                    .child("设置"),
            )
            .child(Self::setting_row(
                &theme,
                "语言",
                "界面显示语言：默认跟随系统",
                Self::dropdown_label(&theme, "跟随系统"),
            ))
            .child(Self::setting_row(
                &theme,
                "应用主题",
                "在浅色与深色 Fluent 2 主题之间切换",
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
                "界面字体",
                "选择系统已安装的字体；未显式指定字体的文本都会使用它",
                Self::dropdown_label(&theme, "Microsoft YaHei UI"),
            ))
            .child(Self::setting_row(
                &theme,
                "字号",
                "基础正文字号（9-18），影响表格与说明文字",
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
                "字体粗细",
                "设置正文常规字重；标题和强调文字保持原有层级",
                Self::dropdown_label(&theme, "常规 (Regular 400)"),
            ))
            .child(Self::setting_row(
                &theme,
                "窗口背景材质",
                "调整 Windows 11 原生云母 (Mica) 与纯色背景效果",
                Self::dropdown_label(&theme, "Mica 云母"),
            ))
            .child(Self::setting_row(
                &theme,
                "默认起始页",
                "任务管理器每次启动时打开的页面（点击切换）",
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
                "刷新速度",
                "实时数据采样间隔（点击在高/正常/低之间切换）",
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
                            "高 (0.5 秒)"
                        } else if self.settings.refresh_ms <= 1000 {
                            "正常 (1 秒)"
                        } else {
                            "低 (2 秒)"
                        },
                    )),
            ))
            .child(Self::setting_row(
                &theme,
                "关于 RTaskManager",
                "Rust + GPUI Kit 实现的 Windows 任务管理器，参考 KTaskManager",
                Button::new("settings-about")
                    .label("查看详情")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.about_open = true;
                        cx.notify();
                    })),
            ))
    }
}
