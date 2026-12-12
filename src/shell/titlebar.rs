//! Custom title bar: brand mark, the search box and the window buttons.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Theme, h_flex, input::Input};
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;
use crate::z::zp;

impl TaskManager {
    pub(crate) fn render_titlebar(
        &self,
        theme: &Theme,
        _window: &Window,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let right_buttons = h_flex()
            .absolute()
            .right_0()
            .top_0()
            .h(zp(52.))
            .items_center()
            .child(window_button(
                IconName::Minus,
                theme,
                false,
                move |window, _| window.minimize_window(),
            ))
            .child(window_button(
                IconName::Square,
                theme,
                false,
                move |window, _| window.zoom_window(),
            ))
            .child(window_button(
                IconName::Close,
                theme,
                true,
                move |_, cx: &mut App| cx.quit(),
            ));

        // Gradient tile instead of a flat swatch: the only saturated element in
        // the title bar, so the app reads as one brand mark next to the name.
        let logo = div()
            .size(zp(18.))
            .rounded(zp(5.))
            .bg(linear_gradient(
                135.0,
                linear_color_stop(hsla(0.60, 0.88, 0.55, 1.0), 0.0),
                linear_color_stop(hsla(0.51, 0.82, 0.42, 1.0), 1.0),
            ))
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::new(IconName::LayoutDashboard)
                    .size(zp(11.))
                    .text_color(hsla(0.0, 0.0, 1.0, 1.0)),
            );

        div()
            .id("titlebar")
            .relative()
            .h(zp(52.))
            .flex_shrink_0()
            .w_full()
            .bg(theme.background.opacity(if self.settings.backdrop == 0 {
                1.0
            } else {
                0.62
            }))
            .border_b_1()
            .border_color(theme.border.opacity(0.55))
            // Windows resolves the bar as the window caption, so the OS itself
            // drags the window, snaps it (Aero Snap) and maximises it on a
            // double click. Starting the move manually in `on_mouse_down` only
            // worked while the div happened to be hit-testable.
            .window_control_area(WindowControlArea::Drag)
            .child(
                h_flex()
                    .h_full()
                    .pl_3()
                    .gap_2()
                    .items_center()
                    .child(logo)
                    .child(
                        div()
                            .text_size(zp(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground.opacity(0.88))
                            .child(i18n::tr("Task Manager")),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(zp(11.))
                    .flex()
                    .justify_center()
                    .child(
                        h_flex()
                            .w(zp(340.))
                            .h(zp(30.))
                            .pl_2()
                            .pr_2()
                            .gap_2()
                            .rounded(zp(6.))
                            .bg(theme.tokens.table)
                            .border_1()
                            .border_color(theme.border.opacity(0.8))
                            .items_center()
                            .child(
                                Icon::new(IconName::Search)
                                    .size(zp(13.))
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.search).appearance(false)),
                            ),
                    ),
            )
            .child(right_buttons)
    }
}

fn window_button(
    icon: IconName,
    theme: &Theme,
    danger: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = if danger {
        hsla(0.0, 0.78, 0.52, 1.0)
    } else {
        theme.foreground.opacity(0.09)
    };
    let fg = if danger {
        theme.foreground.opacity(0.85)
    } else {
        theme.foreground.opacity(0.72)
    };
    div()
        .w(zp(40.))
        .h(zp(52.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(hover_bg))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| action(window, cx))
        .child(Icon::new(icon).size(zp(12.)).text_color(fg))
}
